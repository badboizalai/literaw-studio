//! Onboarding state persistence & bundled sample RAW commands (SPEC-U07 T-U07-01).
//!
//! Covers `onboarding_get_state`, `onboarding_set_state`, `samples_list`, `samples_open`,
//! plus manifest validation (`TC-UNIT-ONB-011`).

use crate::gpu_switch::GpuSwitchState;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::gpu::GpuTier;
use crate::ipc::guard::{IpcResult, ipc_guard, ipc_guard_with_request};
use literaw_core::settings::{GpuBackend, GpuSettings, SettingsStore};
use literaw_gpu::adapters::{Api, Tier};
use literaw_gpu::selftest::{DEFAULT_DEADLINE, SelftestConfig, SelftestError, SelftestReport};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

/// Expected schema version for `onboarding.json` (`contracts/onboarding-state.schema.json`).
pub const ONBOARDING_SCHEMA_VERSION: u32 = 1;

/// Maximum `budgetMs` accepted by `app_gpu_selftest` (`contracts/ipc-onboarding.md` §1).
pub const MAX_SELFTEST_BUDGET_MS: u32 = 3_000;

/// Maximum combined size of bundled sample RAW images (40 MiB, REQ-U07-24).
pub const MAX_SAMPLES_TOTAL_BYTES: u64 = 40 * 1024 * 1024;

/// Allowed RAW extensions for bundled sample images.
const RAW_EXTENSIONS: &[&str] = &[
    "dng", "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2", "pef", "srw",
];

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum OnboardingGenre {
    Portrait,
    Wedding,
    Yearbook,
    Studio,
    Travel,
    Street,
    Social,
    Product,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum OnboardingSkill {
    Beginner,
    Hobbyist,
    Pro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum GpuVerdict {
    Ready,
    Slow,
    Cpu,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum OnboardingGpuTier {
    A,
    B,
    C,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum OnboardingGpuBackend {
    Dx12,
    Vulkan,
    Warp,
    Cpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum OnboardingAiRuntime {
    Directml,
    Cpu,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OnboardingGpu {
    pub verdict: GpuVerdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<OnboardingGpuTier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<OnboardingGpuBackend>,
    pub warp: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selftest_ms: Option<u32>,
    pub ai: OnboardingAiRuntime,
    pub checked_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TourStatus {
    Never,
    InProgress,
    Finished,
    Exited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OnboardingTour {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<TourStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_step: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_steps: Option<Vec<String>>,
}

/// Persisted onboarding state (`contracts/onboarding-state.schema.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OnboardingState {
    pub schema: u32,
    pub setup_version: Option<u32>,
    pub skipped: bool,
    pub genres: Vec<OnboardingGenre>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<OnboardingSkill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<OnboardingGpu>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tour: Option<OnboardingTour>,
    pub coach_marks_enabled: bool,
    pub coach_marks_seen: Vec<String>,
}

impl Default for OnboardingState {
    fn default() -> Self {
        Self {
            schema: ONBOARDING_SCHEMA_VERSION,
            setup_version: None,
            skipped: false,
            genres: Vec::new(),
            skill: None,
            gpu: None,
            tour: None,
            coach_marks_enabled: true,
            coach_marks_seen: Vec::new(),
        }
    }
}

/// Public sample metadata returned by `samples_list` (`contracts/ipc-onboarding.md` §1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SampleInfo {
    pub id: String,
    pub file: String,
    pub bytes: u32,
    pub has_face: bool,
    pub license: String,
    pub source: String,
}

/// Result of `samples_open` (`contracts/ipc-onboarding.md` §1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SampleOpenResult {
    pub path: String,
}

/// Result of `app_gpu_selftest` (`contracts/ipc-onboarding.md` §1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GpuSelftestResult {
    pub tier: GpuTier,
    pub warp: bool,
    pub backend: GpuBackend,
    pub adapter_name: String,
    pub ms: u32,
}

/// On-disk entry inside `resources/samples/manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SampleManifestEntry {
    pub id: String,
    pub file: String,
    pub bytes: u32,
    pub sha256: String,
    pub has_face: bool,
    pub license: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_release: Option<String>,
}

impl From<&SampleManifestEntry> for SampleInfo {
    fn from(entry: &SampleManifestEntry) -> Self {
        Self {
            id: entry.id.clone(),
            file: entry.file.clone(),
            bytes: entry.bytes,
            has_face: entry.has_face,
            license: entry.license.clone(),
            source: entry.source.clone(),
        }
    }
}

/// On-disk `resources/samples/manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SamplesManifest {
    pub version: u32,
    pub samples: Vec<SampleManifestEntry>,
}

/// Validation errors for `resources/samples/` (`TC-UNIT-ONB-011`, REQ-U07-24).
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("manifest i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("manifest json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported manifest version: {0}")]
    UnsupportedVersion(u32),
    #[error("missing or invalid LICENSE file (must mention CC0)")]
    MissingLicenseFile,
    #[error("sample count must be 0 or 3..=5, got {0}")]
    InvalidCount(usize),
    #[error("non-empty sample bundle must include at least one portrait with hasFace=true")]
    MissingPortraitFace,
    #[error("duplicate sample id: {0}")]
    DuplicateId(String),
    #[error("invalid sample id: {0}")]
    InvalidId(String),
    #[error("invalid sample file name or extension: {0}")]
    InvalidFile(String),
    #[error("sample {0} must use a CC0 license")]
    InvalidLicense(String),
    #[error("sample {0} is missing source attribution")]
    MissingSource(String),
    #[error("sample {0} hasFace=true but is missing modelRelease")]
    MissingModelRelease(String),
    #[error("sample {0} has invalid sha256 hex digest")]
    InvalidSha256(String),
    #[error("sample {0} file missing on disk")]
    MissingFile(String),
    #[error("sample {id} size mismatch: expected {expected}, actual {actual}")]
    SizeMismatch {
        id: String,
        expected: u64,
        actual: u64,
    },
    #[error("sample {0} sha256 mismatch")]
    Sha256Mismatch(String),
    #[error("total sample size {0} bytes exceeds limit")]
    TotalSizeExceeded(u64),
}

/// Validates [`OnboardingState`] against `contracts/onboarding-state.schema.json`.
fn validate_state(state: &OnboardingState) -> Result<(), &'static str> {
    if state.schema != ONBOARDING_SCHEMA_VERSION {
        return Err("/schema");
    }
    if let Some(v) = state.setup_version
        && v < 1
    {
        return Err("/setupVersion");
    }
    if state.genres.len() > 3 {
        return Err("/genres");
    }
    let mut seen_genres = HashSet::with_capacity(state.genres.len());
    for g in &state.genres {
        if !seen_genres.insert(*g) {
            return Err("/genres");
        }
    }
    if let Some(gpu) = &state.gpu {
        if let Some(name) = &gpu.adapter_name
            && name.chars().count() > 128
        {
            return Err("/gpu/adapterName");
        }
        if gpu.checked_at.trim().is_empty() {
            return Err("/gpu/checkedAt");
        }
    }
    let mut seen_cm = HashSet::with_capacity(state.coach_marks_seen.len());
    for id in &state.coach_marks_seen {
        if !is_valid_coach_mark_id(id) || !seen_cm.insert(id.as_str()) {
            return Err("/coachMarksSeen");
        }
    }
    Ok(())
}

fn is_valid_coach_mark_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() == 4
        && bytes[0] == b'c'
        && bytes[1] == b'm'
        && bytes[2] == b'0'
        && (b'1'..=b'7').contains(&bytes[3])
}

fn is_safe_filename(name: &str) -> bool {
    let mut comps = Path::new(name).components();
    matches!(comps.next(), Some(Component::Normal(_))) && comps.next().is_none()
}

fn is_valid_sample_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_valid_sha256_hex(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn has_raw_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            let lower = ext.to_ascii_lowercase();
            RAW_EXTENSIONS.contains(&lower.as_str())
        })
}

fn map_io_error(err: &io::Error, disk_full_code: ErrorCode) -> IpcError {
    if is_disk_full(err) {
        return IpcError::new(disk_full_code);
    }
    match err.kind() {
        io::ErrorKind::PermissionDenied => IpcError::new(ErrorCode::Permission),
        io::ErrorKind::NotFound => IpcError::new(ErrorCode::NotFound),
        _ => IpcError::new(ErrorCode::Unknown),
    }
}

fn is_disk_full(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::StorageFull {
        return true;
    }
    #[cfg(unix)]
    if err.raw_os_error() == Some(28) {
        return true;
    }
    #[cfg(windows)]
    if err.raw_os_error() == Some(112) {
        return true;
    }
    false
}

pub(crate) fn backup_corrupt(path: &Path) -> bool {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let base_name = path.file_name().map_or_else(
        || "onboarding.json".into(),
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

fn unique_tmp_path(target: &Path) -> PathBuf {
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let base = target
        .file_name()
        .map_or_else(|| "tmp".to_owned(), |n| n.to_string_lossy().into_owned());
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!(".{base}.tmp.{pid}.{seq}"))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp = unique_tmp_path(path);
    let write_res = (|| -> io::Result<()> {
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
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_res
}

fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Reads `onboarding.json` from `path`.
///
/// Missing file returns defaults. Corrupt or schema-invalid JSON is renamed to `.corrupt-<ts>`
/// and defaults are returned. I/O read errors propagate as `E_PERMISSION` / `E_UNKNOWN`.
///
/// # Errors
/// `E_PERMISSION` or `E_UNKNOWN` on non-`NotFound` I/O read errors.
pub fn onboarding_get_state_at(path: &Path) -> Result<OnboardingState, IpcError> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(OnboardingState::default());
        }
        Err(err) => return Err(map_io_error(&err, ErrorCode::Unknown)),
    };

    match serde_json::from_slice::<OnboardingState>(&bytes) {
        Ok(state) if validate_state(&state).is_ok() => Ok(state),
        _ => {
            let backed_up = backup_corrupt(path);
            tracing::warn!(
                backed_up,
                "onboarding state corrupt; backed up and returning defaults"
            );
            Ok(OnboardingState::default())
        }
    }
}

/// Validates and atomically writes `onboarding.json` to `path` (tmp + rename).
///
/// # Errors
/// `E_INVALID_ARG` on invalid state, `E_PERMISSION` or `E_UNKNOWN` on I/O errors.
pub fn onboarding_set_state_at(path: &Path, state: &OnboardingState) -> Result<(), IpcError> {
    if let Err(field) = validate_state(state) {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", field));
    }
    let mut bytes =
        serde_json::to_vec_pretty(state).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    bytes.push(b'\n');
    write_atomic(path, &bytes).map_err(|err| map_io_error(&err, ErrorCode::Unknown))
}

fn read_manifest_from(samples_dir: &Path) -> Result<Option<SamplesManifest>, IpcError> {
    let manifest_path = samples_dir.join("manifest.json");
    let bytes = match fs::read(&manifest_path) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(map_io_error(&err, ErrorCode::Unknown)),
    };
    let manifest: SamplesManifest = serde_json::from_slice(&bytes).map_err(|_| {
        tracing::warn!("samples manifest is invalid JSON");
        IpcError::new(ErrorCode::Unknown)
    })?;
    if manifest.version != 1 {
        tracing::warn!(
            version = manifest.version,
            "unsupported samples manifest version"
        );
        return Err(IpcError::new(ErrorCode::Unknown));
    }
    Ok(Some(manifest))
}

/// Lists bundled samples from `samples_dir/manifest.json`.
///
/// Missing or empty manifest returns an empty list so the UI hides tour entry points.
///
/// # Errors
/// `E_PERMISSION` or `E_UNKNOWN` if `manifest.json` exists but cannot be read or parsed.
pub fn samples_list_from(samples_dir: &Path) -> Result<Vec<SampleInfo>, IpcError> {
    let Some(manifest) = read_manifest_from(samples_dir)? else {
        return Ok(Vec::new());
    };
    Ok(manifest.samples.iter().map(SampleInfo::from).collect())
}

/// Copies the requested sample RAW image from `samples_src_dir` into `dest_dir` atomically.
///
/// Rejects any `id` not present in `manifest.json`. Idempotent: if the destination file already
/// exists and matches the manifest SHA-256, returns its path without rewriting.
///
/// # Errors
/// `E_NOT_FOUND`, `E_PERMISSION`, `E_EXPORT_DISK`, or `E_UNKNOWN`.
pub fn samples_open_from(
    samples_src_dir: &Path,
    dest_dir: &Path,
    id: &str,
) -> Result<SampleOpenResult, IpcError> {
    let Some(manifest) = read_manifest_from(samples_src_dir)? else {
        return Err(IpcError::new(ErrorCode::NotFound));
    };
    let entry = manifest
        .samples
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;

    if !is_safe_filename(&entry.file) || !is_valid_sha256_hex(&entry.sha256) {
        tracing::warn!(sample_id = %entry.id, "invalid sample manifest entry");
        return Err(IpcError::new(ErrorCode::NotFound));
    }

    let dest_path = dest_dir.join(&entry.file);
    if dest_path.is_file()
        && let Ok(existing_sha) = sha256_file(&dest_path)
        && existing_sha == entry.sha256
    {
        return Ok(SampleOpenResult {
            path: dest_path.to_string_lossy().into_owned(),
        });
    }

    let src_path = samples_src_dir.join(&entry.file);
    let mut src_file =
        fs::File::open(&src_path).map_err(|err| map_io_error(&err, ErrorCode::Unknown))?;

    fs::create_dir_all(dest_dir).map_err(|err| map_io_error(&err, ErrorCode::ExportDisk))?;
    let tmp_path = unique_tmp_path(&dest_path);

    let copy_res = (|| -> Result<String, IpcError> {
        let mut dst_file =
            fs::File::create(&tmp_path).map_err(|err| map_io_error(&err, ErrorCode::ExportDisk))?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = src_file
                .read(&mut buf)
                .map_err(|err| map_io_error(&err, ErrorCode::Unknown))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            dst_file
                .write_all(&buf[..n])
                .map_err(|err| map_io_error(&err, ErrorCode::ExportDisk))?;
        }
        let digest = hex_lower(&hasher.finalize());
        if digest != entry.sha256 {
            tracing::warn!(sample_id = %entry.id, "bundled sample sha256 mismatch");
            return Err(IpcError::new(ErrorCode::Unknown));
        }
        dst_file
            .sync_all()
            .map_err(|err| map_io_error(&err, ErrorCode::ExportDisk))?;
        drop(dst_file);
        fs::rename(&tmp_path, &dest_path)
            .map_err(|err| map_io_error(&err, ErrorCode::ExportDisk))?;
        #[cfg(unix)]
        if let Ok(dir) = fs::File::open(dest_dir) {
            let _ = dir.sync_all();
        }
        Ok(dest_path.to_string_lossy().into_owned())
    })();

    if copy_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }

    Ok(SampleOpenResult { path: copy_res? })
}

/// Validates a `resources/samples/` directory against REQ-U07-24 / AC-U07-17 (`TC-UNIT-ONB-011`).
///
/// Rules:
/// - `manifest.json` (version 1) and `LICENSE` (mentioning CC0) must exist.
/// - `samples` may be empty (initial state), OR contain 3..=5 RAW files with total size <= 40 MiB.
/// - Non-empty bundles must include at least one `hasFace: true` portrait.
/// - Each entry must have a unique safe id, safe RAW filename, CC0 license, non-empty source,
///   valid SHA-256 matching the file on disk, exact byte length, and `modelRelease` when `hasFace`.
///
/// # Errors
/// Returns [`ManifestError`] describing the first violated rule.
pub fn validate_samples_dir(dir: &Path) -> Result<SamplesManifest, ManifestError> {
    let license_text =
        fs::read_to_string(dir.join("LICENSE")).map_err(|_| ManifestError::MissingLicenseFile)?;
    if !license_text.to_ascii_uppercase().contains("CC0") {
        return Err(ManifestError::MissingLicenseFile);
    }

    let raw = fs::read(dir.join("manifest.json"))?;
    let manifest: SamplesManifest = serde_json::from_slice(&raw)?;
    if manifest.version != 1 {
        return Err(ManifestError::UnsupportedVersion(manifest.version));
    }

    if manifest.samples.is_empty() {
        return Ok(manifest);
    }

    let count = manifest.samples.len();
    if !(3..=5).contains(&count) {
        return Err(ManifestError::InvalidCount(count));
    }

    let mut ids = HashSet::with_capacity(count);
    let mut total_bytes: u64 = 0;
    let mut any_face = false;

    for entry in &manifest.samples {
        if !is_valid_sample_id(&entry.id) {
            return Err(ManifestError::InvalidId(entry.id.clone()));
        }
        if !ids.insert(entry.id.as_str()) {
            return Err(ManifestError::DuplicateId(entry.id.clone()));
        }
        if !is_safe_filename(&entry.file) || !has_raw_extension(&entry.file) {
            return Err(ManifestError::InvalidFile(entry.file.clone()));
        }
        if !entry.license.to_ascii_uppercase().contains("CC0") {
            return Err(ManifestError::InvalidLicense(entry.id.clone()));
        }
        if entry.source.trim().is_empty() {
            return Err(ManifestError::MissingSource(entry.id.clone()));
        }
        if entry.has_face {
            any_face = true;
            let has_release = entry
                .model_release
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty());
            if !has_release {
                return Err(ManifestError::MissingModelRelease(entry.id.clone()));
            }
        }
        if !is_valid_sha256_hex(&entry.sha256) {
            return Err(ManifestError::InvalidSha256(entry.id.clone()));
        }

        total_bytes = total_bytes.saturating_add(u64::from(entry.bytes));
        if total_bytes > MAX_SAMPLES_TOTAL_BYTES {
            return Err(ManifestError::TotalSizeExceeded(total_bytes));
        }

        let file_path = dir.join(&entry.file);
        let meta =
            fs::metadata(&file_path).map_err(|_| ManifestError::MissingFile(entry.id.clone()))?;
        if meta.len() != u64::from(entry.bytes) {
            return Err(ManifestError::SizeMismatch {
                id: entry.id.clone(),
                expected: u64::from(entry.bytes),
                actual: meta.len(),
            });
        }
        let actual_sha = sha256_file(&file_path)?;
        if actual_sha != entry.sha256 {
            return Err(ManifestError::Sha256Mismatch(entry.id.clone()));
        }
    }

    if !any_face {
        return Err(ManifestError::MissingPortraitFace);
    }

    Ok(manifest)
}

fn onboarding_state_path(app: &AppHandle) -> Result<PathBuf, IpcError> {
    let base = match std::env::var_os("APPDATA") {
        Some(dir) => PathBuf::from(dir).join("LiteRAW"),
        None => app
            .path()
            .app_data_dir()
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?,
    };
    Ok(base.join("onboarding.json"))
}

fn samples_dest_dir(app: &AppHandle) -> Result<PathBuf, IpcError> {
    let base = match std::env::var_os("LOCALAPPDATA") {
        Some(dir) => PathBuf::from(dir).join("LiteRAW"),
        None => app
            .path()
            .app_local_data_dir()
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?,
    };
    Ok(base.join("samples"))
}

fn samples_source_dir(app: &AppHandle) -> PathBuf {
    if let Ok(res_dir) = app.path().resource_dir() {
        let bundled = res_dir.join("samples");
        if bundled.join("manifest.json").is_file() {
            return bundled;
        }
    }
    let dev_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/samples");
    if dev_dir.join("manifest.json").is_file() {
        return dev_dir;
    }
    app.path()
        .resource_dir()
        .map_or(dev_dir, |d| d.join("samples"))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, IpcError> + Send + 'static,
) -> Result<T, IpcError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
}

/// Returns the persisted onboarding state (`%APPDATA%/LiteRAW/onboarding.json`).
///
/// # Errors
/// `E_PERMISSION` or `E_UNKNOWN` on I/O read failure.
#[tauri::command]
pub async fn onboarding_get_state(app: AppHandle) -> IpcResult<OnboardingState> {
    ipc_guard("onboarding_get_state", move || async move {
        let path = onboarding_state_path(&app)?;
        blocking(move || onboarding_get_state_at(&path)).await
    })
    .await
}

/// Validates and atomically persists onboarding state (`%APPDATA%/LiteRAW/onboarding.json`).
///
/// # Errors
/// `E_INVALID_ARG`, `E_PERMISSION`, or `E_UNKNOWN`.
#[tauri::command]
pub async fn onboarding_set_state(app: AppHandle, state: OnboardingState) -> IpcResult<()> {
    ipc_guard_with_request("onboarding_set_state", &state, || async {
        let path = onboarding_state_path(&app)?;
        let state = state.clone();
        blocking(move || onboarding_set_state_at(&path, &state)).await
    })
    .await
}

/// Lists bundled sample RAW images from `resources/samples/manifest.json`.
///
/// # Errors
/// `E_PERMISSION` or `E_UNKNOWN` if the manifest exists but is unreadable/corrupt.
#[tauri::command]
pub async fn samples_list(app: AppHandle) -> IpcResult<Vec<SampleInfo>> {
    ipc_guard("samples_list", move || async move {
        let src_dir = samples_source_dir(&app);
        blocking(move || samples_list_from(&src_dir)).await
    })
    .await
}

/// Copies a bundled sample RAW image into `%LOCALAPPDATA%/LiteRAW/samples/` (idempotent via
/// SHA-256) and returns its path for `lib_open_path`.
///
/// # Errors
/// `E_NOT_FOUND`, `E_PERMISSION`, `E_EXPORT_DISK`, or `E_UNKNOWN`.
#[tauri::command]
pub async fn samples_open(app: AppHandle, id: String) -> IpcResult<SampleOpenResult> {
    ipc_guard_with_request("samples_open", &id, || async {
        let src_dir = samples_source_dir(&app);
        let dest_dir = samples_dest_dir(&app)?;
        let id = id.clone();
        blocking(move || samples_open_from(&src_dir, &dest_dir, &id)).await
    })
    .await
}

pub(crate) fn settings_backend_to_api(backend: GpuBackend) -> Api {
    match backend {
        GpuBackend::Dx12 => Api::Dx12,
        GpuBackend::Vulkan => Api::Vulkan,
        GpuBackend::Warp => Api::Warp,
    }
}

fn map_selftest_report(report: SelftestReport) -> GpuSelftestResult {
    GpuSelftestResult {
        tier: match report.tier {
            Tier::A => GpuTier::A,
            Tier::B => GpuTier::B,
            Tier::C => GpuTier::C,
        },
        warp: report.warp,
        backend: match report.backend {
            Api::Dx12 => GpuBackend::Dx12,
            Api::Vulkan => GpuBackend::Vulkan,
            Api::Warp => GpuBackend::Warp,
        },
        adapter_name: report.adapter_name,
        ms: report.ms,
    }
}

fn map_selftest_error(err: &SelftestError) -> IpcError {
    match err {
        SelftestError::GpuUnavailable => IpcError::new(ErrorCode::GpuUnavailable),
        SelftestError::DeviceLost => IpcError::new(ErrorCode::GpuDeviceLost),
        SelftestError::Timeout => IpcError::new(ErrorCode::Timeout),
    }
}

/// Builds a [`SelftestConfig`] from `settings.gpu` and validates `budget_ms <= 3000`.
///
/// # Errors
/// Returns `E_INVALID_ARG` (`path: "/budgetMs"`) when `budget_ms > 3000`.
pub fn selftest_config_from_settings(
    gpu: &GpuSettings,
    budget_ms: u32,
) -> Result<SelftestConfig, IpcError> {
    if budget_ms > MAX_SELFTEST_BUDGET_MS {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "/budgetMs"));
    }
    Ok(SelftestConfig {
        adapter: gpu.adapter.clone(),
        backend: settings_backend_to_api(gpu.backend),
        deadline: DEFAULT_DEADLINE,
    })
}

/// Runs the 1 MP × 3-pass GPU self-test on a background thread using the adapter configured in
/// `settings.gpu` (`contracts/ipc-onboarding.md` §1–2, REQ-U07-09, REQ-U07-10).
///
/// # Errors
/// `E_INVALID_ARG` (`budgetMs > 3000`), `E_INVALID_STATE` during a GPU switch,
/// `E_GPU_UNAVAILABLE`, `E_GPU_DEVICE_LOST`, or `E_TIMEOUT`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State by value.
pub async fn app_gpu_selftest(
    store: tauri::State<'_, Arc<SettingsStore>>,
    switch: tauri::State<'_, Arc<GpuSwitchState>>,
    budget_ms: u32,
) -> IpcResult<GpuSelftestResult> {
    switch.check_accepting()?;
    let gpu = store.get().gpu;
    ipc_guard_with_request("app_gpu_selftest", &budget_ms, || async move {
        let cfg = selftest_config_from_settings(&gpu, budget_ms)?;
        blocking(move || {
            literaw_gpu::selftest::run_selftest(&cfg)
                .map(map_selftest_report)
                .map_err(|err| {
                    tracing::warn!(error = %err, "gpu self-test failed");
                    map_selftest_error(&err)
                })
        })
        .await
    })
    .await
}

#[cfg(test)]
mod selftest_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::ipc::error::ParamValue;

    // TC-INT-ONB-001: budgetMs > 3000 is rejected with E_INVALID_ARG; valid budgets inherit settings.gpu.
    #[test]
    fn selftest_config_validates_budget_and_uses_gpu_settings() {
        let gpu = GpuSettings {
            adapter: "10de:2503:0".into(),
            backend: GpuBackend::Vulkan,
            pending_switch: None,
        };
        let cfg = selftest_config_from_settings(&gpu, 2_000).expect("2000 ms is valid");
        assert_eq!(cfg.adapter, "10de:2503:0");
        assert_eq!(cfg.backend, Api::Vulkan);
        assert_eq!(cfg.deadline, DEFAULT_DEADLINE);

        assert!(selftest_config_from_settings(&gpu, 3_000).is_ok());

        let err = selftest_config_from_settings(&gpu, 3_001).expect_err("3001 ms must fail");
        assert_eq!(err.code, ErrorCode::InvalidArg);
        assert_eq!(
            err.params.as_ref().and_then(|p| p.get("path")),
            Some(&ParamValue::Str("/budgetMs".into()))
        );
    }

    // TC-INT-ONB-001: selftest errors map to F04 error codes.
    #[test]
    fn selftest_errors_map_to_f04_codes() {
        assert_eq!(
            map_selftest_error(&SelftestError::GpuUnavailable).code,
            ErrorCode::GpuUnavailable
        );
        assert_eq!(
            map_selftest_error(&SelftestError::DeviceLost).code,
            ErrorCode::GpuDeviceLost
        );
        assert_eq!(
            map_selftest_error(&SelftestError::Timeout).code,
            ErrorCode::Timeout
        );
    }

    // TC-INT-ONB-001: GpuSelftestResult serializes camelCase matching ipc-onboarding.md §1.
    #[test]
    fn selftest_result_serializes_to_ipc_contract() {
        let dto = map_selftest_report(SelftestReport {
            tier: Tier::B,
            warp: false,
            backend: Api::Dx12,
            adapter_name: "Intel(R) Iris(R) Xe Graphics".into(),
            ms: 412,
        });
        let val = serde_json::to_value(&dto).expect("serialize");
        assert_eq!(
            val,
            serde_json::json!({
                "tier": "B",
                "warp": false,
                "backend": "dx12",
                "adapterName": "Intel(R) Iris(R) Xe Graphics",
                "ms": 412
            })
        );

        let warp_dto = map_selftest_report(SelftestReport {
            tier: Tier::C,
            warp: true,
            backend: Api::Warp,
            adapter_name: "Microsoft Basic Render Driver".into(),
            ms: 2850,
        });
        let warp_val = serde_json::to_value(&warp_dto).expect("serialize warp");
        assert_eq!(warp_val["tier"], "C");
        assert_eq!(warp_val["warp"], true);
        assert_eq!(warp_val["backend"], "warp");
    }

    // TC-INT-ONB-001: full Tauri IPC invocation of `app_gpu_selftest` validates `{budgetMs}`
    // and executes on a background thread using `SettingsStore`.
    #[test]
    fn app_gpu_selftest_ipc_roundtrip() {
        use tauri::http::HeaderMap;
        use tauri::ipc::{CallbackFn, InvokeBody};
        use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
        use tauri::webview::InvokeRequest;
        use tauri::{WebviewUrl, WebviewWindowBuilder};

        fn invoke(
            webview: &tauri::WebviewWindow<MockRuntime>,
            cmd: &str,
            body: serde_json::Value,
        ) -> Result<serde_json::Value, serde_json::Value> {
            let url = if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            };
            let req = InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: url.parse().unwrap(),
                body: InvokeBody::Json(body),
                headers: HeaderMap::new(),
                invoke_key: INVOKE_KEY.to_owned(),
            };
            get_ipc_response(webview, req).map(|b| match b {
                tauri::ipc::InvokeResponseBody::Json(s) => serde_json::from_str(&s).unwrap(),
                tauri::ipc::InvokeResponseBody::Raw(raw) => serde_json::from_slice(&raw).unwrap(),
            })
        }

        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(SettingsStore::load(dir.path().join("settings.json")));
        let app = mock_builder()
            .manage(store)
            .manage(Arc::<GpuSwitchState>::default())
            .invoke_handler(tauri::generate_handler![app_gpu_selftest])
            .build(mock_context(tauri::test::noop_assets()))
            .unwrap();
        let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .build()
            .unwrap();

        let bad = invoke(
            &webview,
            "app_gpu_selftest",
            serde_json::json!({ "budgetMs": 3001 }),
        )
        .unwrap_err();
        assert_eq!(bad["code"], "E_INVALID_ARG");
        assert_eq!(bad["params"]["path"], "/budgetMs");

        match invoke(
            &webview,
            "app_gpu_selftest",
            serde_json::json!({ "budgetMs": 2000 }),
        ) {
            Ok(val) => {
                assert!(matches!(val["tier"].as_str(), Some("A" | "B" | "C")));
                assert!(val["warp"].is_boolean());
                assert!(matches!(
                    val["backend"].as_str(),
                    Some("dx12" | "vulkan" | "warp")
                ));
                assert!(val["adapterName"].as_str().is_some_and(|s| !s.is_empty()));
                assert!(val["ms"].as_u64().is_some_and(|ms| ms <= 5_000));
            }
            Err(err) => {
                assert_eq!(err["code"], "E_GPU_UNAVAILABLE");
            }
        }
    }
}
