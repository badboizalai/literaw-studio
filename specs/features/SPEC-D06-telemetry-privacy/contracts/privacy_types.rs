//! PHÁC THẢO — SPEC-D06 v0.2 (CHG-0110). Phạm vi v1: đồng ý + báo lỗi.
//! `literaw_telemetry::privacy` = phần thuần (guard, envelope, không mạng, không tauri).
//! `literaw_app::privacy` = ConsentStore (trên `SettingsStore`), gửi, IPC `priv_*`.
//! Dep thêm: `sentry` (default-features = false, không feature transport; chỉ kiểu envelope) — Q-D06-03.
use std::path::Path;
use std::time::SystemTime;

// ───────── literaw-core::settings (khối `privacy`, x-owner SPEC-D06) ─────────
/// Thêm vào `PrivacySettings` đã có (`air_gapped`, `extra`). Mặc định: tắt/None (REQ-D06-01).
pub struct PrivacySettings {
    pub air_gapped: bool,
    pub telemetry: bool, // luôn false ở v1
    pub crash_reports: bool,
    pub consent_version: Option<String>,
    pub consent_at: Option<String>, // RFC 3339
}

// ───────── literaw-app::privacy::consent (DEC-144) ─────────
pub const POLICY_VERSION: &str = "1.0.0"; // đồng bộ chính sách Legal duyệt
/// Đích gửi, cố định lúc biên dịch như `net::models::MODELS_HOST`. None => công tắc ẩn (REQ-D06-12).
pub const SENTRY_DSN: Option<&str> = option_env!("LITERAW_SENTRY_DSN");

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    CrashReports,
    Telemetry,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentSource {
    FirstRunDialog,
    Settings,
    PolicyMajorReset,
}

pub struct ConsentStore {/* Arc<SettingsStore>, đường dẫn consent-log.jsonl, khả dụng của từng mục đích */}
impl ConsentStore {
    /// Hiệu lực = công tắc bật && cùng major POLICY_VERSION && đích khả dụng && !air_gapped.
    pub fn crash_allowed(&self) -> bool {
        unimplemented!()
    }
    pub fn needs_prompt(&self) -> bool {
        unimplemented!()
    }
    /// Bật: ghi nhật ký trước rồi mới lưu. Tắt: lưu trước. Dùng `SettingsStore::update_internal`.
    pub fn set(
        &self,
        crash: bool,
        telemetry: bool,
        source: ConsentSource,
    ) -> Result<String, PrivacyError> {
        unimplemented!()
    }
}

// ───────── literaw-telemetry::privacy::guard (REQ-D06-08, -09) ─────────
#[derive(Default)]
pub struct RuntimeSensitive {
    pub home: Option<String>,
    pub username: Option<String>,
    pub computer_name: Option<String>,
    pub recent_file_stems: Vec<String>, // ≤ 200, từ LibraryIndex
    pub license_lid: Option<String>,    // None tới khi SPEC-D04 merge
    pub machine_hash: Option<String>,   // None tới khi SPEC-D04 merge
}
pub enum GuardVerdict {
    Clean,
    Blocked { category: &'static str },
} // không trả giá trị trùng
pub struct PiiGuard {/* mẫu F06 (dùng chung với bundle.rs) + giá trị runtime ≥ 3 ký tự */}
impl PiiGuard {
    pub fn new(rt: RuntimeSensitive) -> Self {
        unimplemented!()
    }
    /// Duyệt từng giá trị chuỗi; whitelist theo khóa `version`/`driver`/`build` như F06.
    pub fn check(&self, value: &serde_json::Value) -> GuardVerdict {
        unimplemented!()
    }
    /// Ghi đè cùng độ dài mọi lần xuất hiện UTF-8/UTF-16LE trong BẢN SAO minidump.
    pub fn scrub_minidump(&self, bytes: &mut [u8]) {
        unimplemented!()
    }
}

// ───────── literaw-telemetry::privacy::crash_envelope (REQ-D06-13..-17) ─────────
pub const MAX_BYTES: usize = 5 * 1024 * 1024; // sau gzip
pub struct CrashEnvelope {
    pub event_id: String, // tất định từ id báo cáo => xem trước trùng byte với lần gửi
    pub json: Vec<u8>,    // header + item event; đúng byte hiển thị (FR-196)
    pub minidump: Option<Vec<u8>>, // đã scrub
}
impl CrashEnvelope {
    /// Đọc `<id>-panic.json` hoặc `<id>.dmp.json`; thay `<h:xxxxxxxx>` bằng `<h:0>`; không user/server_name/sent_at.
    pub fn build(
        crash_dir: &Path,
        id: &str,
        include_minidump: bool,
        guard: &PiiGuard,
    ) -> Result<Self, PrivacyError> {
        unimplemented!()
    }
    pub fn to_gzip(&self) -> Result<Vec<u8>, PrivacyError> {
        unimplemented!()
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionOutcome {
    Exited,
    Crashed,
    Abnormal,
}
/// Một mục `sessions` tổng hợp: không did/sid, `started` làm tròn xuống giờ (REQ-D06-16).
pub fn session_envelope(
    started: SystemTime,
    outcome: SessionOutcome,
    release: &str,
    environment: &str,
) -> Result<Vec<u8>, PrivacyError> {
    unimplemented!()
}

// Thêm vào `literaw_telemetry::crash::CrashLedger` (cộng thêm, không đổi hành vi F06):
//   fn last_launch(&self) -> io::Result<Option<(SystemTime, bool /* clean_exit */)>>  // gọi TRƯỚC record_start
//   fn delete_reports(&self) -> io::Result<usize>                                    // giữ ledger.json

// ───────── literaw-app::net::crash (REQ-D06-05, -14, -15) ─────────
pub struct CrashSender {/* origin của DSN, OnceLock<reqwest::blocking::Client>, redirect none */}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FailReason {
    TooLarge,
    PiiBlocked,
    Network,
}
pub enum SendOutcome {
    Sent { event_id: String },
    Failed { reason: FailReason },
}
impl CrashSender {
    /// ≤ 3 lần thử (mạng, 429, 5xx). `allowed` được hỏi trước mỗi lần thử và mỗi khối body ≤ 16 KiB.
    pub fn send(&self, body: Vec<u8>, allowed: &dyn Fn() -> bool) -> Result<(), FailReason> {
        unimplemented!()
    }
}
/// Một dòng `crash/crash-sent.jsonl`, giữ 90 ngày.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SentRecord {
    pub report_id: String,
    pub event_id: String,
    pub at: String,
    pub bytes: u32,
    pub minidump: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum PrivacyError {
    #[error("io")]
    Io(#[from] std::io::Error),
    #[error("json")]
    Json(#[from] serde_json::Error),
    #[error("not_found")]
    NotFound,
    #[error("pii_blocked")]
    PiiBlocked { category: &'static str },
    #[error("purpose_unavailable")]
    Unavailable,
}

// ───────── HOÃN SAU v1 (REQ-D06-07, -10, -11) ─────────
// `Event`, `track()`, `Outbox`, `TelemetryId`: không hiện thực ở v1. Danh mục: `telemetry-event.schema.json`.
// Khi mở lại: enum Rust là nguồn (DEC-012), không thuộc tính `String` (DEC-147).
