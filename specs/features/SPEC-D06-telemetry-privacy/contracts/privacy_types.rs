//! PHÁC THẢO — SPEC-D06. Module `literaw_telemetry::privacy` (crate của SPEC-F06) + glue `literaw-app::privacy`.
//! Deps thêm: sentry (default-features=false, chỉ transport rustls), uuid (v4), flate2, aho-corasick (Q-D06-03).
//! NGUYÊN TẮC: không kiểu nào ở đây chứa String tự do đi vào payload (DEC-147).
use serde::Serialize;
use std::time::SystemTime;

// ───────── Đồng ý (DEC-144) ─────────
pub const POLICY_VERSION: &str = "1.0.0";          // đồng bộ chính sách Legal duyệt
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Consent { pub telemetry: bool, pub crash_reports: bool }   // Default = cả hai false (REQ-D06-01)
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose { CrashReports, Telemetry }
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentSource { FirstRunDialog, Settings, PolicyMajorReset, DeleteMyData }
pub struct ConsentStore { /* settings.privacy + consent-log.jsonl */ }
impl ConsentStore {
    pub fn load() -> Self { unimplemented!() }
    pub fn current(&self) -> Consent { unimplemented!() }
    /// Lưu nguyên tử + append consent-log; áp dụng ngay; trả consent_version.
    pub fn set(&mut self, purpose: Purpose, granted: bool, source: ConsentSource) -> Result<String, PrivacyError> { unimplemented!() }
    /// consent_version major < POLICY_VERSION major -> reset cả hai về false (REQ-D06-06).
    pub fn needs_prompt(&self) -> bool { unimplemented!() }
}

// ───────── Danh mục sự kiện đóng v1 ─────────
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "e", rename_all = "snake_case")]
pub enum Event {
    AppStart { day: u16, os_build: OsBuild, locale: Locale, gpu_vendor: GpuVendor, ram: RamBucket },
    StartupPerf { day: u16, kind: StartKind, ms: MsBucket },
    RawOpen { day: u16, make: CameraMake, format: RawFormat, ms: MsBucket },
    ExportDone { day: u16, format: ExportFormat, count: CountBucket, ms: MsBucket },
    ToolUsed { day: u16, tool: ToolId },
    PresetApplied { day: u16, preset: PresetId },
    AiFeatureUsed { day: u16, feature: AiFeature, provider: AiProvider, ms: MsBucket },
    AiModelDownload { day: u16, model: ModelId, ok: bool },
    LanguageChanged { day: u16, to: Locale },
    ErrorShown { day: u16, code: ErrorCodeId },
}
// Các enum dưới đây khớp `contracts/telemetry-event.schema.json` ($defs); ToolId/ModelId/ErrorCodeId sinh lúc build.
#[derive(Debug, Clone, Copy, Serialize)] pub enum OsBuild { Win10_22h2, Win11_23h2, Win11_24h2, Win11_25h2, Other }
#[derive(Debug, Clone, Copy, Serialize)] pub enum Locale { Vi, En }
#[derive(Debug, Clone, Copy, Serialize)] pub enum GpuVendor { Nvidia, Amd, Intel, Qualcomm, MicrosoftWarp, Other }
#[derive(Debug, Clone, Copy, Serialize)] pub enum RamBucket { Le8, Le16, Le32, Gt32 }
#[derive(Debug, Clone, Copy, Serialize)] pub enum StartKind { Cold, Warm }
#[derive(Debug, Clone, Copy, Serialize)] pub enum MsBucket { Lt100, Lt300, Lt1s, Lt3s, Lt10s, Ge10s }
#[derive(Debug, Clone, Copy, Serialize)] pub enum CountBucket { One, N2_10, N11_50, N51_200, Gt200 }
#[derive(Debug, Clone, Copy, Serialize)] pub enum CameraMake { Fujifilm, Sony, Canon, Nikon, Panasonic, OmOlympus, DngOther, NonRaw }
#[derive(Debug, Clone, Copy, Serialize)] pub enum RawFormat { Raf, Arw, Cr2, Cr3, Nef, Nrw, Rw2, Orf, Dng, Jpeg, Tiff, Png, Heic, Other }
#[derive(Debug, Clone, Copy, Serialize)] pub enum ExportFormat { Jpeg, Tiff, Png, Avif }
#[derive(Debug, Clone, Copy, Serialize)] pub enum AiFeature { FaceDetect, FaceParse, SubjectMask, SkyMask, PersonMask, Remove, Denoise }
#[derive(Debug, Clone, Copy, Serialize)] pub enum AiProvider { Directml, Cpu, Other }
#[derive(Debug, Clone, Copy, Serialize)] pub struct ToolId(pub &'static str);     // chỉ tạo qua ToolId::ALL (build.rs)
#[derive(Debug, Clone, Copy, Serialize)] pub enum PresetId { Official(&'static str), UserDefined }
#[derive(Debug, Clone, Copy, Serialize)] pub struct ModelId(pub &'static str);    // từ models.lock.json lúc build
#[derive(Debug, Clone, Copy, Serialize)] pub struct ErrorCodeId(pub &'static str); // từ ErrorCode F04

/// Nhánh sớm: consent tắt / air-gapped / không endpoint -> return (≤ 20 ns, không cấp phát).
pub fn track(ev: Event) { unimplemented!() }

// ───────── Outbox & ID ─────────
pub struct Outbox { /* telemetry-outbox.jsonl, ≤ 200, bỏ cũ nhất */ }
impl Outbox {
    pub const MAX_EVENTS: usize = 200;
    pub fn push(&mut self, ev: &Event) -> Result<(), PrivacyError> { unimplemented!() }
    pub fn preview_bytes(&self) -> Vec<u8> { unimplemented!() }       // đúng byte sẽ gửi (FR-196)
    pub fn purge(&mut self, purpose: Purpose) { unimplemented!() }    // ≤ 1 s (REQ-D06-05)
}
pub struct TelemetryId { pub id: uuid::Uuid, pub created: SystemTime }
impl TelemetryId {
    pub const ROTATE_DAYS: u64 = 90;
    pub fn get_or_rotate(now: SystemTime) -> Self { unimplemented!() }
    pub fn reset() -> Self { unimplemented!() }
}

// ───────── PiiGuard (REQ-D06-09) ─────────
pub struct RuntimeSensitive { pub home: Option<String>, pub username: Option<String>, pub computer_name: Option<String>,
    pub recent_file_stems: Vec<String>, pub license_lid: Option<String>, pub machine_hash: Option<String>, pub salt_hex: Option<String> }
pub struct PiiGuard { /* regex F06 + AhoCorasick(runtime) */ }
pub enum GuardVerdict { Clean, Blocked { category: &'static str } }   // không trả giá trị trùng
impl PiiGuard {
    pub fn new(rt: &RuntimeSensitive) -> Self { unimplemented!() }
    pub fn check(&self, bytes: &[u8]) -> GuardVerdict { unimplemented!() }
}

// ───────── Crash upload (DEC-148) ─────────
pub struct CrashUploader { /* sentry transport, dsn từ config env, không integration */ }
pub struct CrashContext { pub app_version: String, pub build: String, pub os_build: OsBuild, pub gpu_vendor: GpuVendor,
    pub gpu_driver: Option<String> /* dạng số phiên bản, whitelist F06 */, pub backend: Option<&'static str>, pub locale: Locale, pub raw_make: Option<CameraMake> }
pub enum SendOutcome { Sent, Skipped { reason: SendSkip } }
pub enum SendSkip { ConsentOff, AirGapped, TooLarge, PiiBlocked, NetworkFailed }
impl CrashUploader {
    pub const MAX_BYTES: usize = 5 * 1024 * 1024;
    /// include_minidump chỉ true khi người dùng tick cho đúng báo cáo này (REQ-D06-13).
    pub fn send(&self, crash_id: &str, include_minidump: bool, ctx: &CrashContext, guard: &PiiGuard) -> SendOutcome { unimplemented!() }
}

#[derive(Debug, thiserror::Error)]
pub enum PrivacyError {
    #[error("io")] Io(#[from] std::io::Error),
    #[error("schema")] Schema,
    #[error("consent_off")] ConsentOff,
}
