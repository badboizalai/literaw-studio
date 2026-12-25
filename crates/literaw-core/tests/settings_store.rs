//! SPEC-U09 T-U09-02: SettingsStore lenient load, atomic writes, read-only guards, and reset.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use literaw_core::settings::{
    CanvasBg, GpuBackend, LoadReport, Locale, PreviewQualitySetting, Settings, SettingsStore,
    StoreError, Theme, TooltipMode,
};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, Registry};

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static SEQ: AtomicU32 = AtomicU32::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "literaw-settings-store-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn settings_path(&self) -> PathBuf {
        self.0.join("settings.json")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Default)]
struct WarnCapture {
    records: Arc<Mutex<Vec<(String, String)>>>,
}

struct FieldVisitor {
    field: Option<String>,
    all_values: String,
}

impl Visit for FieldVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let rendered = format!("{value:?}");
        if field.name() == "field" {
            self.field = Some(rendered.trim_matches('"').to_owned());
        }
        self.all_values.push_str(&rendered);
        self.all_values.push(' ');
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "field" {
            self.field = Some(value.to_owned());
        }
        self.all_values.push_str(value);
        self.all_values.push(' ');
    }
}

impl<S: tracing::Subscriber> Layer<S> for WarnCapture {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
        if *event.metadata().level() != tracing::Level::WARN {
            return;
        }
        let mut visitor = FieldVisitor {
            field: None,
            all_values: String::new(),
        };
        event.record(&mut visitor);
        self.records
            .lock()
            .unwrap()
            .push((visitor.field.unwrap_or_default(), visitor.all_values));
    }
}

// TC-UNIT-SET-002 (AC-U09-02): bad fields reset individually with warn logs containing field path
// and never logging path values; valid sibling fields are preserved.
#[test]
fn lenient_load_resets_only_invalid_fields_and_logs_field_paths() {
    let tmp = TempDir::new("lenient");
    let path = tmp.settings_path();
    let secret_path = "/Users/secret-user/PrivatePhotos/cache";
    let doc = json!({
        "schema_version": 2,
        "locale": "en",
        "theme": "light",
        "ui": {
            "canvas_bg": "gray18",
            "custom_panel": true
        },
        "tooltip": {
            "mode": "shift",
            "delay_ms": 9999
        },
        "performance": {
            "preview_quality": "high",
            "threads": "abc",
            "max_sessions": 99
        },
        "cache": {
            "thumbs_max_gb": 0.25,
            "ai_max_mb": 4096
        },
        "paths": {
            "export_default": 42,
            "cache_dir": secret_path,
            "sidecar_fallback": "nope"
        },
        "sidecar": {
            "history_persist": 500
        }
    });
    fs::write(&path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();

    let capture = WarnCapture::default();
    let subscriber = Registry::default().with(capture.clone());
    let store = tracing::subscriber::with_default(subscriber, || SettingsStore::load(&path));

    let s = store.get();
    // Valid fields survive untouched.
    assert_eq!(s.locale, Locale::En);
    assert_eq!(s.theme, Theme::Light);
    assert_eq!(s.ui.canvas_bg, CanvasBg::Gray18);
    assert_eq!(s.ui.extra.get("custom_panel"), Some(&json!(true)));
    assert_eq!(s.tooltip.mode, TooltipMode::Shift);
    assert_eq!(s.performance.preview_quality, PreviewQualitySetting::High);
    assert_eq!(s.cache.ai_max_mb, 4096);
    assert_eq!(s.paths.cache_dir.as_deref(), Some(secret_path));

    // Invalid fields fell back to defaults.
    let def = Settings::default();
    assert_eq!(s.tooltip.delay_ms, def.tooltip.delay_ms);
    assert_eq!(s.performance.threads, def.performance.threads);
    assert_eq!(s.performance.max_sessions, def.performance.max_sessions);
    assert!((s.cache.thumbs_max_gb - def.cache.thumbs_max_gb).abs() < f32::EPSILON);
    assert_eq!(s.paths.export_default, def.paths.export_default);
    assert_eq!(s.paths.sidecar_fallback, def.paths.sidecar_fallback);
    assert_eq!(s.sidecar.history_persist, def.sidecar.history_persist);

    let report = store.take_load_report().expect("non-empty load report");
    assert_eq!(report.migrated_from, None);
    assert!(!report.corrupt_backup);
    assert!(!report.newer_version);
    for expected in [
        "/tooltip/delay_ms",
        "/performance/threads",
        "/performance/max_sessions",
        "/cache/thumbs_max_gb",
        "/paths/export_default",
        "/paths/sidecar_fallback",
        "/sidecar/history_persist",
    ] {
        assert!(
            report.reset_fields.contains(&expected.to_owned()),
            "missing reset field {expected} in {:?}",
            report.reset_fields
        );
    }
    // Second call returns None (only returned on first call after startup).
    assert_eq!(store.take_load_report(), None);

    // Warn logs contain field paths and never leak path values.
    let logs = capture.records.lock().unwrap();
    assert_eq!(logs.len(), report.reset_fields.len());
    for expected in &report.reset_fields {
        assert!(
            logs.iter().any(|(field, _)| field == expected),
            "missing warn log for {expected}"
        );
    }
    for (_, all) in logs.iter() {
        assert!(
            !all.contains(secret_path),
            "log must never contain path values: {all}"
        );
    }
}

// TC-UNIT-SET-002 (AC-U09-02): corrupt JSON is renamed to `.corrupt-<ts>` and defaults are used.
#[test]
fn corrupt_json_is_backed_up_and_uses_defaults() {
    let tmp = TempDir::new("corrupt");
    let path = tmp.settings_path();
    let broken = "{ not valid json !!!";
    fs::write(&path, broken).unwrap();

    let store = SettingsStore::load(&path);
    assert_eq!(store.get(), Settings::default());
    let report = store.take_load_report().expect("corrupt report");
    assert_eq!(
        report,
        LoadReport {
            migrated_from: None,
            reset_fields: Vec::new(),
            corrupt_backup: true,
            newer_version: false,
        }
    );

    let backups: Vec<PathBuf> = fs::read_dir(&tmp.0)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("settings.json.corrupt-"))
        })
        .collect();
    assert_eq!(backups.len(), 1, "expected one corrupt backup");
    assert_eq!(fs::read_to_string(&backups[0]).unwrap(), broken);
}

// TC-UNIT-SET-002 (AC-U09-02): newer schema_version uses defaults in memory and never overwrites file.
#[test]
fn newer_schema_version_uses_defaults_and_never_overwrites_file() {
    let tmp = TempDir::new("newer");
    let path = tmp.settings_path();
    let future = serde_json::to_string_pretty(&json!({
        "schema_version": 3,
        "theme": "light",
        "future_block": { "enabled": true }
    }))
    .unwrap();
    fs::write(&path, &future).unwrap();

    let store = SettingsStore::load(&path);
    assert_eq!(store.get(), Settings::default());
    let report = store.take_load_report().expect("newer version report");
    assert!(report.newer_version);
    assert!(!report.corrupt_backup);

    // Even if the user mutates settings during the session, the newer-version file is untouched.
    let (updated, paths) = store
        .apply_patch(&json!({ "theme": "light" }))
        .expect("in-memory patch works");
    assert_eq!(updated.theme, Theme::Light);
    assert_eq!(paths, vec!["/theme".to_owned()]);
    drop(store);

    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        future,
        "newer schema_version file must never be overwritten"
    );
}

// TC-UNIT-SET-001 / REQ-U09-02: SettingsStore::load migrates v1 to v2, writes `.v1.bak`,
// and records `migrated_from = Some(1)` in LoadReport.
#[test]
fn load_migrates_v1_and_records_load_report() {
    let tmp = TempDir::new("migrate_v1");
    let path = tmp.settings_path();
    let v1 = serde_json::to_string_pretty(&json!({
        "schema_version": 1,
        "color": { "work_space": "prophoto" },
        "tooltip": { "enabled": false, "delay_ms": 450 },
        "paths": { "cache_max_gb": 5 }
    }))
    .unwrap();
    fs::write(&path, &v1).unwrap();

    let store = SettingsStore::load(&path);
    let s = store.get();
    assert_eq!(s.schema_version, 2);
    assert_eq!(s.tooltip.mode, TooltipMode::Off);
    assert_eq!(s.tooltip.delay_ms, 400);
    assert!((s.cache.thumbs_max_gb - 5.0).abs() < f32::EPSILON);

    let report = store.take_load_report().expect("migration report");
    assert_eq!(report.migrated_from, Some(1));
    assert!(report.reset_fields.is_empty());
    assert!(!report.corrupt_backup);
    assert!(!report.newer_version);

    let bak = path.with_extension("v1.bak");
    assert_eq!(fs::read_to_string(bak).unwrap(), v1);
    let persisted: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(persisted["schema_version"], 2);
}

// REQ-U09-05 / ipc-settings.md §1: read-only fields rejected; invalid patch applies nothing;
// valid patch writes atomically and reports changed JSON Pointer paths; reset_section works.
#[test]
#[allow(clippy::too_many_lines)]
fn patch_validation_readonly_guards_and_reset_section() {
    let tmp = TempDir::new("patch");
    let path = tmp.settings_path();
    let store = SettingsStore::load(&path);

    let events: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
    let events_sink = Arc::clone(&events);
    store.subscribe(move |paths| {
        events_sink.lock().unwrap().push(paths.to_vec());
    });

    // Read-only paths are rejected with E_INVALID_ARG{path}.
    for (patch, expected_path) in [
        (json!({ "schema_version": 1 }), "/schema_version"),
        (json!({ "gpu": { "adapter": "warp" } }), "/gpu/adapter"),
        (json!({ "gpu": { "backend": "vulkan" } }), "/gpu/backend"),
        (
            json!({ "paths": { "cache_dir": "/tmp/a" } }),
            "/paths/cache_dir",
        ),
        (
            json!({ "paths": { "models_dir": "/tmp/b" } }),
            "/paths/models_dir",
        ),
        (
            json!({ "paths": { "presets_dir": "/tmp/c" } }),
            "/paths/presets_dir",
        ),
        (
            json!({ "paths": { "logs_dir": "/tmp/d" } }),
            "/paths/logs_dir",
        ),
    ] {
        let err = store
            .apply_patch(&patch)
            .expect_err("must reject read-only");
        assert!(
            matches!(err, StoreError::InvalidArg { ref path } if path == expected_path),
            "expected InvalidArg({expected_path}), got {err:?}"
        );
    }

    // Whole-patch validation: one bad field means nothing is applied.
    let err = store
        .apply_patch(&json!({
            "theme": "light",
            "performance": { "threads": 128 }
        }))
        .expect_err("threads > 64 must fail");
    assert!(
        matches!(err, StoreError::InvalidArg { ref path } if path == "/performance/threads"),
        "unexpected error: {err:?}"
    );
    assert_eq!(store.get().theme, Theme::Dark, "nothing applied on error");

    // Valid patch applies, persists atomically, and notifies subscribers.
    let (s, changed) = store
        .apply_patch(&json!({
            "theme": "light",
            "performance": { "threads": 8, "max_sessions": 2 },
            "paths": { "export_default": "/exports", "sidecar_fallback": true }
        }))
        .expect("valid patch");
    assert_eq!(s.theme, Theme::Light);
    assert_eq!(s.performance.threads, 8);
    assert_eq!(s.performance.max_sessions, 2);
    assert_eq!(s.paths.export_default, "/exports");
    assert!(s.paths.sidecar_fallback);
    assert_eq!(
        changed,
        vec![
            "/paths/export_default",
            "/paths/sidecar_fallback",
            "/performance/max_sessions",
            "/performance/threads",
            "/theme",
        ]
    );

    // Reload from disk matches in-memory state.
    let reloaded = SettingsStore::load(&path);
    assert_eq!(reloaded.get(), s);

    // Internal update can set read-only paths/gpu fields.
    store
        .update_internal(|s| {
            s.gpu.backend = GpuBackend::Vulkan;
            s.paths.cache_dir = Some("/data/cache".into());
        })
        .expect("internal update");

    // reset_section rejects read-only root sections.
    assert!(matches!(
        store.reset_section("schema_version"),
        Err(StoreError::InvalidArg { ref path }) if path == "/schema_version"
    ));
    assert!(matches!(
        store.reset_section("gpu"),
        Err(StoreError::InvalidArg { ref path }) if path == "/gpu"
    ));
    assert!(matches!(
        store.reset_section("nonexistent"),
        Err(StoreError::InvalidArg { ref path }) if path == "/nonexistent"
    ));

    // reset_section("paths") resets writable fields while preserving read-only dir fields.
    let (after_paths_reset, reset_paths) = store.reset_section("paths").expect("reset paths");
    assert_eq!(after_paths_reset.paths.export_default, "");
    assert!(!after_paths_reset.paths.sidecar_fallback);
    assert_eq!(
        after_paths_reset.paths.cache_dir.as_deref(),
        Some("/data/cache")
    );
    assert_eq!(
        reset_paths,
        vec!["/paths/export_default", "/paths/sidecar_fallback"]
    );

    // reset_section("performance") resets performance block.
    let (after_perf_reset, perf_paths) = store
        .reset_section("performance")
        .expect("reset performance");
    assert_eq!(after_perf_reset.performance.threads, 0);
    assert_eq!(after_perf_reset.performance.max_sessions, 3);
    assert_eq!(
        perf_paths,
        vec!["/performance/max_sessions", "/performance/threads"]
    );

    assert!(!events.lock().unwrap().is_empty());
}

// Helper child process for TC-INT-SET-001. Only runs when LITERAW_KILL_TEST_PATH is set.
#[test]
#[ignore = "spawned by atomic_write_survives_200_kills"]
fn kill_writer_child() {
    let file_path = PathBuf::from(std::env::var("LITERAW_KILL_TEST_PATH").expect("path env"));
    let store = SettingsStore::load(&file_path);
    let mut flip = false;
    loop {
        flip = !flip;
        let patch = if flip {
            json!({
                "theme": "light",
                "performance": { "threads": 4 },
                "cache": { "ai_max_mb": 4096 }
            })
        } else {
            json!({
                "theme": "dark",
                "performance": { "threads": 8 },
                "cache": { "ai_max_mb": 2048 }
            })
        };
        let _ = store.apply_patch(&patch);
    }
}

// TC-INT-SET-001 (AC-U09-01): kill the writer process 200 times mid-write; settings.json is always
// a complete, valid v1 or v2 JSON document (never truncated or corrupt).
#[test]
fn atomic_write_survives_200_kills() {
    let tmp = TempDir::new("kill200");
    let path = tmp.settings_path();
    let initial = Settings::default();
    fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

    let exe = std::env::current_exe().expect("test binary path");
    for i in 0..200u32 {
        let mut child = Command::new(&exe)
            .args(["--exact", "kill_writer_child", "--ignored", "--nocapture"])
            .env("LITERAW_KILL_TEST_PATH", &path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn writer child");

        // Jitter between 0 and 1.5 ms so kills land across write/fsync/rename phases.
        let delay_us = u64::from((i * 73) % 1500);
        if delay_us > 0 {
            std::thread::sleep(Duration::from_micros(delay_us));
        }
        let _ = child.kill();
        let _ = child.wait();

        let bytes = fs::read(&path).expect("settings.json must always exist");
        let parsed: Value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|e| panic!("corrupt JSON after kill #{i}: {e}"));
        let version = parsed["schema_version"].as_u64();
        assert!(
            matches!(version, Some(1 | 2)),
            "unexpected schema_version after kill #{i}: {parsed}"
        );
        let typed: Settings = serde_json::from_value(parsed)
            .unwrap_or_else(|e| panic!("invalid Settings after kill #{i}: {e}"));
        assert!(
            matches!(typed.performance.threads, 0 | 4 | 8),
            "unexpected threads after kill #{i}: {}",
            typed.performance.threads
        );
    }
}
