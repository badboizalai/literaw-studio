//! `SettingsStore` (SPEC-U09 T-U09-02): lenient field-by-field load, atomic writes,
//! JSON merge patch validation, read-only guards, section reset, and change subscribers.

use super::migrate::migrate_v1;
use super::types::{
    AiSettings, CacheSettings, ColorSettings, Extra, GpuSettings, LoadReport, PathSettings,
    PendingSwitch, PerformanceSettings, PrivacySettings, SETTINGS_SCHEMA_VERSION, Settings,
    ShortcutSettings, SidecarSettings, TooltipSettings,
};
use super::ui::{
    FONT_SCALES, MAX_SESSION_IMAGES, PANEL_WIDTH_MAX, PANEL_WIDTH_MIN, PanelsSettings, UiSettings,
};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

const READONLY_PATH_FIELDS: &[&str] = &["cache_dir", "models_dir", "presets_dir", "logs_dir"];
const CONSENT_FIELDS: &[&str] = &[
    "telemetry",
    "crash_reports",
    "consent_version",
    "consent_at",
];

type ChangeListener = Arc<dyn Fn(&[String]) + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("invalid setting at {path}")]
    InvalidArg { path: String },
    #[error("settings i/o: {0}")]
    Io(#[from] io::Error),
    #[error("settings json: {0}")]
    Json(#[from] serde_json::Error),
}

struct StoreState {
    settings: Settings,
    load_report: Option<LoadReport>,
    startup_report: Option<LoadReport>,
    newer_version: bool,
}

/// Thread-safe store owning `settings.json` (REQ-U09-01, REQ-U09-03, REQ-U09-05).
pub struct SettingsStore {
    path: PathBuf,
    state: Mutex<StoreState>,
    listeners: Mutex<Vec<ChangeListener>>,
}

impl SettingsStore {
    /// Loads `settings.json` leniently: migrates v1, backs up corrupt JSON as `.corrupt-<ts>`,
    /// keeps newer `schema_version` untouched on disk, and resets only invalid fields.
    #[must_use]
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let (settings, report, newer_version) = load_from_disk(&path);
        let non_empty = report.migrated_from.is_some()
            || !report.reset_fields.is_empty()
            || report.corrupt_backup
            || report.newer_version;
        let stored_report = non_empty.then_some(report);
        Self {
            path,
            state: Mutex::new(StoreState {
                settings,
                load_report: stored_report.clone(),
                startup_report: stored_report,
                newer_version,
            }),
            listeners: Mutex::new(Vec::new()),
        }
    }

    /// Emits `tracing::warn!` for any issues recorded during startup load.
    /// Useful when `SettingsStore::load` runs before logging is initialized (`main.rs`).
    pub fn log_load_report(&self) {
        let report = self.lock_state().startup_report.clone();
        if let Some(report) = report {
            emit_report_warnings(&report);
        }
    }

    /// Returns a snapshot of the current settings.
    #[must_use]
    pub fn get(&self) -> Settings {
        self.lock_state().settings.clone()
    }

    /// The backing file, whose directory also holds the local consent log.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A newer schema allows in-memory updates only.
    #[must_use]
    pub fn is_read_only_on_disk(&self) -> bool {
        self.lock_state().newer_version
    }

    /// Returns the startup [`LoadReport`] once; subsequent calls return `None`.
    #[must_use]
    pub fn take_load_report(&self) -> Option<LoadReport> {
        self.lock_state().load_report.take()
    }

    /// Registers a callback invoked with changed JSON Pointer paths after each mutation.
    pub fn subscribe(&self, listener: impl Fn(&[String]) + Send + Sync + 'static) {
        let mut guard = self
            .listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.push(Arc::new(listener));
    }

    /// Applies an RFC 7396 JSON merge patch. Rejects read-only fields and validates the entire
    /// resulting document before mutating or persisting (REQ-U09-05, `ipc-settings.md` §1).
    ///
    /// # Errors
    /// Returns [`StoreError::InvalidArg`] on read-only or invalid fields, or I/O errors on save.
    pub fn apply_patch(&self, patch: &Value) -> Result<(Settings, Vec<String>), StoreError> {
        check_readonly_patch(patch)?;

        let (updated, changed) = {
            let mut state = self.lock_state();
            let old_doc = serde_json::to_value(&state.settings)?;
            let mut candidate = old_doc.clone();
            merge_patch(&mut candidate, patch);

            let new_settings = parse_strict(&candidate)?;
            let new_doc = serde_json::to_value(&new_settings)?;
            let changed = diff_pointers(&old_doc, &new_doc);

            if !changed.is_empty() {
                if !state.newer_version {
                    write_settings_atomic(&self.path, &new_settings)?;
                }
                state.settings = new_settings.clone();
            }
            (new_settings, changed)
        };

        if !changed.is_empty() {
            self.notify(&changed);
        }
        Ok((updated, changed))
    }

    /// Resets a top-level schema section to its defaults, preserving read-only fields.
    ///
    /// # Errors
    /// Returns [`StoreError::InvalidArg`] for read-only or unknown sections, or I/O errors on save.
    pub fn reset_section(&self, section: &str) -> Result<(Settings, Vec<String>), StoreError> {
        let (updated, changed) = {
            let mut state = self.lock_state();
            let old_doc = serde_json::to_value(&state.settings)?;
            let mut next = state.settings.clone();
            apply_section_reset(&mut next, section)?;
            let new_doc = serde_json::to_value(&next)?;
            let changed = diff_pointers(&old_doc, &new_doc);

            if !changed.is_empty() {
                if !state.newer_version {
                    write_settings_atomic(&self.path, &next)?;
                }
                state.settings = next.clone();
            }
            (next, changed)
        };

        if !changed.is_empty() {
            self.notify(&changed);
        }
        Ok((updated, changed))
    }

    /// Internal mutation hook for core subsystems (`gpu_select`, `paths_move`) that own
    /// fields read-only to the UI.
    ///
    /// # Errors
    /// Returns [`StoreError`] if validation or atomic persistence fails.
    pub fn update_internal(
        &self,
        mutate: impl FnOnce(&mut Settings),
    ) -> Result<(Settings, Vec<String>), StoreError> {
        let (updated, changed) = {
            let mut state = self.lock_state();
            let old_doc = serde_json::to_value(&state.settings)?;
            let mut next = state.settings.clone();
            mutate(&mut next);
            next.schema_version = SETTINGS_SCHEMA_VERSION;
            let new_doc = serde_json::to_value(&next)?;
            let validated = parse_strict(&new_doc)?;
            let validated_doc = serde_json::to_value(&validated)?;
            let changed = diff_pointers(&old_doc, &validated_doc);

            if !changed.is_empty() {
                if !state.newer_version {
                    write_settings_atomic(&self.path, &validated)?;
                }
                state.settings = validated.clone();
            }
            (validated, changed)
        };

        if !changed.is_empty() {
            self.notify(&changed);
        }
        Ok((updated, changed))
    }

    fn lock_state(&self) -> MutexGuard<'_, StoreState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn notify(&self, paths: &[String]) {
        let listeners: Vec<ChangeListener> = self
            .listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for listener in listeners {
            listener(paths);
        }
    }
}

fn load_from_disk(path: &Path) -> (Settings, LoadReport, bool) {
    let mut report = LoadReport::default();
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return (Settings::default(), report, false);
        }
        Err(_) => {
            tracing::warn!(field = "/", "failed to read settings file; using defaults");
            return (Settings::default(), report, false);
        }
    };

    let mut doc: Value = match serde_json::from_slice::<Value>(&bytes) {
        Ok(v) if v.is_object() => v,
        _ => {
            report.corrupt_backup = backup_corrupt(path);
            tracing::warn!(
                field = "/",
                "settings file corrupt; backed up and using defaults"
            );
            return (Settings::default(), report, false);
        }
    };

    let raw_version = doc.get("schema_version").and_then(Value::as_u64);
    if let Some(v) = raw_version {
        if v > u64::from(SETTINGS_SCHEMA_VERSION) {
            report.newer_version = true;
            tracing::warn!(
                field = "/schema_version",
                schema_version = v,
                "settings schema_version is newer than supported; using defaults without overwriting"
            );
            return (Settings::default(), report, true);
        }
        if v == 1 {
            let _ = write_atomic(&path.with_extension("v1.bak"), &bytes);
            migrate_v1(&mut doc);
            report.migrated_from = Some(1);
        } else if v != u64::from(SETTINGS_SCHEMA_VERSION) {
            report.reset_fields.push("/schema_version".into());
        }
    } else {
        report.reset_fields.push("/schema_version".into());
    }

    let settings = parse_lenient(&doc, &mut report.reset_fields);
    emit_report_warnings(&report);

    if report.migrated_from.is_some() {
        let _ = write_settings_atomic(path, &settings);
    }

    (settings, report, false)
}

fn emit_report_warnings(report: &LoadReport) {
    if report.corrupt_backup {
        tracing::warn!(field = "/", "settings file was corrupt; restored defaults");
    }
    if report.newer_version {
        tracing::warn!(
            field = "/schema_version",
            "settings file has newer schema_version; running with defaults in memory"
        );
    }
    for field in &report.reset_fields {
        tracing::warn!(field = %field, "invalid setting value; using default");
    }
}

fn backup_corrupt(path: &Path) -> bool {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let base_name = path.file_name().map_or_else(
        || "settings.json".into(),
        |n| n.to_string_lossy().into_owned(),
    );
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut candidate = parent.join(format!("{base_name}.corrupt-{ts}"));
    let mut seq = 1u32;
    while candidate.exists() {
        candidate = parent.join(format!("{base_name}.corrupt-{ts}-{seq}"));
        seq = seq.saturating_add(1);
    }
    fs::rename(path, &candidate).is_ok()
}

fn check_readonly_patch(patch: &Value) -> Result<(), StoreError> {
    let Some(obj) = patch.as_object() else {
        return Err(StoreError::InvalidArg { path: "/".into() });
    };
    if obj.contains_key("schema_version") {
        return Err(StoreError::InvalidArg {
            path: "/schema_version".into(),
        });
    }
    if let Some(gpu) = obj.get("gpu") {
        let field_path = gpu
            .as_object()
            .and_then(|m| m.keys().next())
            .map_or_else(|| "/gpu".into(), |k| pointer(&["gpu", k]));
        return Err(StoreError::InvalidArg { path: field_path });
    }
    if let Some(paths) = obj.get("paths") {
        let Some(paths_obj) = paths.as_object() else {
            return Err(StoreError::InvalidArg {
                path: "/paths".into(),
            });
        };
        for &ro in READONLY_PATH_FIELDS {
            if paths_obj.contains_key(ro) {
                return Err(StoreError::InvalidArg {
                    path: pointer(&["paths", ro]),
                });
            }
        }
    }
    if let Some(privacy) = obj.get("privacy") {
        let privacy = privacy.as_object().ok_or_else(|| StoreError::InvalidArg {
            path: "/privacy".into(),
        })?;
        for &field in CONSENT_FIELDS {
            if privacy.contains_key(field) {
                return Err(StoreError::InvalidArg {
                    path: pointer(&["privacy", field]),
                });
            }
        }
    }
    Ok(())
}

fn apply_section_reset(settings: &mut Settings, section: &str) -> Result<(), StoreError> {
    let def = Settings::default();
    match section {
        "schema_version" => {
            return Err(StoreError::InvalidArg {
                path: "/schema_version".into(),
            });
        }
        "gpu" => {
            return Err(StoreError::InvalidArg {
                path: "/gpu".into(),
            });
        }
        "locale" => settings.locale = def.locale,
        "theme" => settings.theme = def.theme,
        "ui" => settings.ui = def.ui,
        "tooltip" => settings.tooltip = def.tooltip,
        "performance" => settings.performance = def.performance,
        "ai" => settings.ai = def.ai,
        "cache" => settings.cache = def.cache,
        "paths" => {
            settings.paths.export_default = def.paths.export_default;
            settings.paths.sidecar_fallback = def.paths.sidecar_fallback;
        }
        "sidecar" => settings.sidecar = def.sidecar,
        "color" => settings.color = def.color,
        "export" => settings.export = def.export,
        "privacy" => {
            settings.privacy = PrivacySettings {
                consent_version: settings.privacy.consent_version.take(),
                consent_at: settings.privacy.consent_at.take(),
                ..def.privacy
            };
        }
        "updates" => settings.updates = def.updates,
        "logging" => settings.logging = def.logging,
        "retouch" => settings.retouch = def.retouch,
        "context" => settings.context = def.context,
        "batch" => settings.batch = def.batch,
        "shortcuts" => settings.shortcuts = def.shortcuts,
        other => {
            return Err(StoreError::InvalidArg {
                path: pointer(&[other]),
            });
        }
    }
    Ok(())
}

fn merge_patch(target: &mut Value, patch: &Value) {
    let Some(patch_obj) = patch.as_object() else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let Some(target_obj) = target.as_object_mut() else {
        return;
    };
    for (k, v) in patch_obj {
        if v.is_null() {
            target_obj.remove(k);
        } else if v.is_object() {
            let entry = target_obj
                .entry(k.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            merge_patch(entry, v);
        } else {
            target_obj.insert(k.clone(), v.clone());
        }
    }
}

enum Mode<'a> {
    Lenient(&'a mut Vec<String>),
    Strict,
}

impl Mode<'_> {
    fn fail(&mut self, path: String) -> Result<(), StoreError> {
        match self {
            Mode::Lenient(resets) => {
                resets.push(path);
                Ok(())
            }
            Mode::Strict => Err(StoreError::InvalidArg { path }),
        }
    }

    fn is_strict(&self) -> bool {
        matches!(self, Mode::Strict)
    }
}

fn parse_lenient(doc: &Value, resets: &mut Vec<String>) -> Settings {
    parse_settings(doc, &mut Mode::Lenient(resets)).unwrap_or_default()
}

fn parse_strict(doc: &Value) -> Result<Settings, StoreError> {
    parse_settings(doc, &mut Mode::Strict)
}

const KNOWN_ROOT_KEYS: &[&str] = &[
    "schema_version",
    "locale",
    "theme",
    "ui",
    "tooltip",
    "gpu",
    "performance",
    "ai",
    "cache",
    "paths",
    "sidecar",
    "color",
    "export",
    "privacy",
    "updates",
    "logging",
    "retouch",
    "context",
    "batch",
    "shortcuts",
];

#[allow(clippy::too_many_lines)]
fn parse_settings(doc: &Value, mode: &mut Mode<'_>) -> Result<Settings, StoreError> {
    let Some(root) = doc.as_object() else {
        mode.fail("/".into())?;
        return Ok(Settings::default());
    };
    let mut s = Settings::default();

    s.locale = parse_enum(root.get("locale"), "/locale", s.locale, mode)?;
    s.theme = parse_enum(root.get("theme"), "/theme", s.theme, mode)?;

    if let Some(obj) = get_object(root.get("ui"), "/ui", mode)? {
        s.ui = parse_ui(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("tooltip"), "/tooltip", mode)? {
        s.tooltip = parse_tooltip(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("gpu"), "/gpu", mode)? {
        s.gpu = parse_gpu(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("performance"), "/performance", mode)? {
        s.performance = parse_performance(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("ai"), "/ai", mode)? {
        s.ai = parse_ai(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("cache"), "/cache", mode)? {
        s.cache = parse_cache(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("paths"), "/paths", mode)? {
        s.paths = parse_paths(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("sidecar"), "/sidecar", mode)? {
        s.sidecar = parse_sidecar(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("color"), "/color", mode)? {
        s.color = parse_color(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("export"), "/export", mode)? {
        s.export.clone_from(obj);
    }
    if let Some(obj) = get_object(root.get("privacy"), "/privacy", mode)? {
        s.privacy = parse_privacy(obj, mode)?;
    }
    if let Some(obj) = get_object(root.get("updates"), "/updates", mode)? {
        s.updates.clone_from(obj);
    }
    if let Some(obj) = get_object(root.get("logging"), "/logging", mode)? {
        s.logging.clone_from(obj);
    }
    if let Some(obj) = get_object(root.get("retouch"), "/retouch", mode)? {
        s.retouch.clone_from(obj);
    }
    if let Some(obj) = get_object(root.get("context"), "/context", mode)? {
        s.context.clone_from(obj);
    }
    if let Some(obj) = get_object(root.get("batch"), "/batch", mode)? {
        s.batch.clone_from(obj);
    }
    if let Some(obj) = get_object(root.get("shortcuts"), "/shortcuts", mode)? {
        s.shortcuts = parse_shortcuts(obj, mode)?;
    }

    for (k, v) in root {
        if !KNOWN_ROOT_KEYS.contains(&k.as_str()) {
            s.extra.insert(k.clone(), v.clone());
        }
    }

    Ok(s)
}

fn parse_ui(obj: &Map<String, Value>, mode: &mut Mode<'_>) -> Result<UiSettings, StoreError> {
    let mut u = UiSettings::default();
    u.canvas_bg = parse_enum(obj.get("canvas_bg"), "/ui/canvas_bg", u.canvas_bg, mode)?;
    u.level = parse_enum(obj.get("level"), "/ui/level", u.level, mode)?;
    u.module = parse_enum(obj.get("module"), "/ui/module", u.module, mode)?;
    if let Some(v) = obj.get("font_scale") {
        #[allow(clippy::float_cmp)] // the three allowed values are exact in binary
        let found = FONT_SCALES
            .into_iter()
            .find(|s| v.as_f64() == Some(f64::from(*s)));
        match found {
            Some(scale) => u.font_scale = scale,
            None => mode.fail("/ui/font_scale".into())?,
        }
    }
    u.last_folder_id = parse_enum(
        obj.get("last_folder_id"),
        "/ui/last_folder_id",
        u.last_folder_id,
        mode,
    )?;
    if let Some(panels) = get_object(obj.get("panels"), "/ui/panels", mode)? {
        u.panels = parse_panels(panels, mode)?;
    }
    u.session = parse_enum(obj.get("session"), "/ui/session", u.session, mode)?;
    let surplus = u
        .session
        .open_images
        .len()
        .saturating_sub(MAX_SESSION_IMAGES);
    u.session.open_images.drain(..surplus);
    collect_extra(
        obj,
        &[
            "canvas_bg",
            "level",
            "module",
            "panels",
            "font_scale",
            "last_folder_id",
            "session",
        ],
        &mut u.extra,
    );
    Ok(u)
}

fn parse_panels(
    obj: &Map<String, Value>,
    mode: &mut Mode<'_>,
) -> Result<PanelsSettings, StoreError> {
    let mut p = PanelsSettings::default();
    for (key, flag) in [
        ("left_collapsed", &mut p.left_collapsed),
        ("right_collapsed", &mut p.right_collapsed),
        ("filmstrip_collapsed", &mut p.filmstrip_collapsed),
    ] {
        *flag = parse_enum(obj.get(key), &pointer(&["ui", "panels", key]), *flag, mode)?;
    }
    // Out-of-range widths are clamped, not rejected (REQ-U01-09).
    for (key, width) in [
        ("left_width", &mut p.left_width),
        ("right_width", &mut p.right_width),
    ] {
        let px: u32 = parse_enum(obj.get(key), &pointer(&["ui", "panels", key]), *width, mode)?;
        *width = px.clamp(PANEL_WIDTH_MIN, PANEL_WIDTH_MAX);
    }
    Ok(p)
}

fn parse_tooltip(
    obj: &Map<String, Value>,
    mode: &mut Mode<'_>,
) -> Result<TooltipSettings, StoreError> {
    reject_unknown_strict(obj, "tooltip", &["mode", "delay_ms", "detail_level"], mode)?;
    let mut t = TooltipSettings::default();
    t.mode = parse_enum(obj.get("mode"), "/tooltip/mode", t.mode, mode)?;
    t.delay_ms = parse_u32_range(
        obj.get("delay_ms"),
        "/tooltip/delay_ms",
        0..=2000,
        t.delay_ms,
        mode,
    )?;
    t.detail_level = parse_enum(
        obj.get("detail_level"),
        "/tooltip/detail_level",
        t.detail_level,
        mode,
    )?;
    Ok(t)
}

fn parse_gpu(obj: &Map<String, Value>, mode: &mut Mode<'_>) -> Result<GpuSettings, StoreError> {
    reject_unknown_strict(obj, "gpu", &["adapter", "backend", "pending_switch"], mode)?;
    let mut g = GpuSettings::default();
    g.adapter = parse_string(obj.get("adapter"), "/gpu/adapter", g.adapter, mode)?;
    g.backend = parse_enum(obj.get("backend"), "/gpu/backend", g.backend, mode)?;
    if let Some(v) = obj.get("pending_switch")
        && !v.is_null()
    {
        match serde_json::from_value::<PendingSwitch>(v.clone()) {
            Ok(ps) => g.pending_switch = Some(ps),
            Err(_) => mode.fail("/gpu/pending_switch".into())?,
        }
    }
    Ok(g)
}

fn parse_performance(
    obj: &Map<String, Value>,
    mode: &mut Mode<'_>,
) -> Result<PerformanceSettings, StoreError> {
    let mut p = PerformanceSettings::default();
    p.preview_quality = parse_enum(
        obj.get("preview_quality"),
        "/performance/preview_quality",
        p.preview_quality,
        mode,
    )?;
    p.threads = parse_u32_range(
        obj.get("threads"),
        "/performance/threads",
        0..=64,
        p.threads,
        mode,
    )?;
    p.max_sessions = parse_u32_range(
        obj.get("max_sessions"),
        "/performance/max_sessions",
        1..=3,
        p.max_sessions,
        mode,
    )?;
    collect_extra(
        obj,
        &["preview_quality", "threads", "max_sessions"],
        &mut p.extra,
    );
    Ok(p)
}

fn parse_ai(obj: &Map<String, Value>, mode: &mut Mode<'_>) -> Result<AiSettings, StoreError> {
    let mut a = AiSettings::default();
    a.provider = parse_enum(obj.get("provider"), "/ai/provider", a.provider, mode)?;
    a.adapter = parse_string(obj.get("adapter"), "/ai/adapter", a.adapter, mode)?;
    a.force_fp32 = parse_bool(obj.get("force_fp32"), "/ai/force_fp32", a.force_fp32, mode)?;
    collect_extra(obj, &["provider", "adapter", "force_fp32"], &mut a.extra);
    Ok(a)
}

fn parse_cache(obj: &Map<String, Value>, mode: &mut Mode<'_>) -> Result<CacheSettings, StoreError> {
    reject_unknown_strict(obj, "cache", &["thumbs_max_gb", "ai_max_mb"], mode)?;
    let mut c = CacheSettings::default();
    c.thumbs_max_gb = parse_f32_range(
        obj.get("thumbs_max_gb"),
        "/cache/thumbs_max_gb",
        1.0..=50.0,
        c.thumbs_max_gb,
        mode,
    )?;
    c.ai_max_mb = parse_u32_range(
        obj.get("ai_max_mb"),
        "/cache/ai_max_mb",
        512..=20480,
        c.ai_max_mb,
        mode,
    )?;
    Ok(c)
}

fn parse_paths(obj: &Map<String, Value>, mode: &mut Mode<'_>) -> Result<PathSettings, StoreError> {
    reject_unknown_strict(
        obj,
        "paths",
        &[
            "export_default",
            "cache_dir",
            "models_dir",
            "presets_dir",
            "logs_dir",
            "sidecar_fallback",
        ],
        mode,
    )?;
    let mut p = PathSettings::default();
    p.export_default = parse_string(
        obj.get("export_default"),
        "/paths/export_default",
        p.export_default,
        mode,
    )?;
    p.cache_dir = parse_opt_string(obj.get("cache_dir"), "/paths/cache_dir", mode)?;
    p.models_dir = parse_opt_string(obj.get("models_dir"), "/paths/models_dir", mode)?;
    p.presets_dir = parse_opt_string(obj.get("presets_dir"), "/paths/presets_dir", mode)?;
    p.logs_dir = parse_opt_string(obj.get("logs_dir"), "/paths/logs_dir", mode)?;
    p.sidecar_fallback = parse_bool(
        obj.get("sidecar_fallback"),
        "/paths/sidecar_fallback",
        p.sidecar_fallback,
        mode,
    )?;
    Ok(p)
}

fn parse_sidecar(
    obj: &Map<String, Value>,
    mode: &mut Mode<'_>,
) -> Result<SidecarSettings, StoreError> {
    let mut sc = SidecarSettings::default();
    sc.history_persist = parse_u32_range(
        obj.get("history_persist"),
        "/sidecar/history_persist",
        0..=200,
        sc.history_persist,
        mode,
    )?;
    collect_extra(obj, &["history_persist"], &mut sc.extra);
    Ok(sc)
}

fn parse_color(obj: &Map<String, Value>, mode: &mut Mode<'_>) -> Result<ColorSettings, StoreError> {
    let mut c = ColorSettings::default();
    c.monitor_profile = parse_string(
        obj.get("monitor_profile"),
        "/color/monitor_profile",
        c.monitor_profile,
        mode,
    )?;
    c.default_output = parse_enum(
        obj.get("default_output"),
        "/color/default_output",
        c.default_output,
        mode,
    )?;
    collect_extra(obj, &["monitor_profile", "default_output"], &mut c.extra);
    Ok(c)
}

fn parse_privacy(
    obj: &Map<String, Value>,
    mode: &mut Mode<'_>,
) -> Result<PrivacySettings, StoreError> {
    let mut p = PrivacySettings::default();
    p.air_gapped = parse_bool(
        obj.get("air_gapped"),
        "/privacy/air_gapped",
        p.air_gapped,
        mode,
    )?;
    p.telemetry = parse_bool(
        obj.get("telemetry"),
        "/privacy/telemetry",
        p.telemetry,
        mode,
    )?;
    p.crash_reports = parse_bool(
        obj.get("crash_reports"),
        "/privacy/crash_reports",
        p.crash_reports,
        mode,
    )?;
    p.consent_version =
        parse_opt_string(obj.get("consent_version"), "/privacy/consent_version", mode)?;
    p.consent_at = parse_opt_string(obj.get("consent_at"), "/privacy/consent_at", mode)?;
    collect_extra(
        obj,
        &[
            "air_gapped",
            "telemetry",
            "crash_reports",
            "consent_version",
            "consent_at",
        ],
        &mut p.extra,
    );
    Ok(p)
}

fn parse_shortcuts(
    obj: &Map<String, Value>,
    mode: &mut Mode<'_>,
) -> Result<ShortcutSettings, StoreError> {
    reject_unknown_strict(obj, "shortcuts", &["preset", "overrides"], mode)?;
    let mut sc = ShortcutSettings::default();
    sc.preset = parse_enum(obj.get("preset"), "/shortcuts/preset", sc.preset, mode)?;
    if let Some(raw) = obj.get("overrides") {
        let Some(map) = raw.as_object() else {
            mode.fail("/shortcuts/overrides".into())?;
            return Ok(sc);
        };
        let mut parsed = BTreeMap::new();
        for (action_id, v) in map {
            let valid = v.as_array().and_then(|arr| {
                if arr.len() > 4 {
                    return None;
                }
                arr.iter()
                    .map(|item| item.as_str().map(str::to_owned))
                    .collect::<Option<Vec<String>>>()
            });
            if let Some(keys) = valid {
                parsed.insert(action_id.clone(), keys);
            } else {
                mode.fail(pointer(&["shortcuts", "overrides", action_id]))?;
            }
        }
        sc.overrides = parsed;
    }
    Ok(sc)
}

fn reject_unknown_strict(
    obj: &Map<String, Value>,
    block: &str,
    allowed: &[&str],
    mode: &mut Mode<'_>,
) -> Result<(), StoreError> {
    if !mode.is_strict() {
        return Ok(());
    }
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            mode.fail(pointer(&[block, key]))?;
        }
    }
    Ok(())
}

fn collect_extra(obj: &Map<String, Value>, known: &[&str], extra: &mut Extra) {
    for (k, v) in obj {
        if !known.contains(&k.as_str()) {
            extra.insert(k.clone(), v.clone());
        }
    }
}

fn get_object<'a>(
    val: Option<&'a Value>,
    path: &str,
    mode: &mut Mode<'_>,
) -> Result<Option<&'a Map<String, Value>>, StoreError> {
    let Some(v) = val else {
        return Ok(None);
    };
    if let Some(obj) = v.as_object() {
        Ok(Some(obj))
    } else {
        mode.fail(path.to_owned())?;
        Ok(None)
    }
}

fn parse_enum<T: DeserializeOwned>(
    val: Option<&Value>,
    path: &str,
    default: T,
    mode: &mut Mode<'_>,
) -> Result<T, StoreError> {
    let Some(v) = val else {
        return Ok(default);
    };
    if let Ok(parsed) = serde_json::from_value(v.clone()) {
        Ok(parsed)
    } else {
        mode.fail(path.to_owned())?;
        Ok(default)
    }
}

fn parse_u32_range(
    val: Option<&Value>,
    path: &str,
    range: std::ops::RangeInclusive<u32>,
    default: u32,
    mode: &mut Mode<'_>,
) -> Result<u32, StoreError> {
    let Some(v) = val else {
        return Ok(default);
    };
    if let Some(n) = v.as_u64().and_then(|n| u32::try_from(n).ok())
        && range.contains(&n)
    {
        return Ok(n);
    }
    mode.fail(path.to_owned())?;
    Ok(default)
}

#[allow(clippy::cast_possible_truncation)]
fn parse_f32_range(
    val: Option<&Value>,
    path: &str,
    range: std::ops::RangeInclusive<f32>,
    default: f32,
    mode: &mut Mode<'_>,
) -> Result<f32, StoreError> {
    let Some(v) = val else {
        return Ok(default);
    };
    if let Some(n) = v.as_f64() {
        let f = n as f32;
        if f.is_finite() && range.contains(&f) {
            return Ok(f);
        }
    }
    mode.fail(path.to_owned())?;
    Ok(default)
}

fn parse_string(
    val: Option<&Value>,
    path: &str,
    default: String,
    mode: &mut Mode<'_>,
) -> Result<String, StoreError> {
    let Some(v) = val else {
        return Ok(default);
    };
    if let Some(s) = v.as_str() {
        return Ok(s.to_owned());
    }
    mode.fail(path.to_owned())?;
    Ok(default)
}

fn parse_opt_string(
    val: Option<&Value>,
    path: &str,
    mode: &mut Mode<'_>,
) -> Result<Option<String>, StoreError> {
    let Some(v) = val else {
        return Ok(None);
    };
    if v.is_null() {
        return Ok(None);
    }
    if let Some(s) = v.as_str() {
        return Ok(Some(s.to_owned()));
    }
    mode.fail(path.to_owned())?;
    Ok(None)
}

fn parse_bool(
    val: Option<&Value>,
    path: &str,
    default: bool,
    mode: &mut Mode<'_>,
) -> Result<bool, StoreError> {
    let Some(v) = val else {
        return Ok(default);
    };
    if let Some(b) = v.as_bool() {
        return Ok(b);
    }
    mode.fail(path.to_owned())?;
    Ok(default)
}

fn pointer(segments: &[&str]) -> String {
    let mut out = String::new();
    for seg in segments {
        out.push('/');
        for ch in seg.chars() {
            match ch {
                '~' => out.push_str("~0"),
                '/' => out.push_str("~1"),
                _ => out.push(ch),
            }
        }
    }
    out
}

fn diff_pointers(old: &Value, new: &Value) -> Vec<String> {
    let mut out = BTreeSet::new();
    diff_walk(old, new, "", &mut out);
    out.into_iter().collect()
}

fn diff_walk(old: &Value, new: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    if old == new {
        return;
    }
    if let (Some(a), Some(b)) = (old.as_object(), new.as_object()) {
        let mut keys = BTreeSet::new();
        keys.extend(a.keys());
        keys.extend(b.keys());
        for k in keys {
            let escaped = k.replace('~', "~0").replace('/', "~1");
            let child = format!("{prefix}/{escaped}");
            match (a.get(k), b.get(k)) {
                (Some(va), Some(vb)) => diff_walk(va, vb, &child, out),
                _ => {
                    out.insert(child);
                }
            }
        }
    } else {
        out.insert(if prefix.is_empty() {
            "/".into()
        } else {
            prefix.to_owned()
        });
    }
}

fn write_settings_atomic(path: &Path, settings: &Settings) -> Result<(), StoreError> {
    let mut bytes = serde_json::to_vec_pretty(settings)?;
    bytes.push(b'\n');
    write_atomic(path, &bytes)?;
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)?;
    #[cfg(unix)]
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Ok(dir) = fs::File::open(parent)
    {
        let _ = dir.sync_all();
    }
    Ok(())
}
