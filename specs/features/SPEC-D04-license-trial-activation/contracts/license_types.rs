//! PHÁC THẢO — SPEC-D04. Crate `literaw-license` (không tauri, không mạng — 01_REPO_STRUCTURE).
//! Deps: ed25519-dalek (verify_strict), base64, hmac, sha2, serde, serde_json, thiserror (Q-D04-03: ưu tiên Cargo.lock; bổ sung BOM khi cargo deny check đạt).
use serde::{Deserialize, Serialize};
use std::time::SystemTime;

// ───────── Định dạng (DEC-135) ─────────
/// "LRL1.<payload_b64url>.<sig_b64url>" — cùng nội dung ở license.lic hoặc dán clipboard.
pub struct LicenseText(String);
impl LicenseText {
    /// Bỏ khoảng trắng/xuống dòng thừa; không chấp nhận padding '='.
    pub fn parse(s: &str) -> Result<Self, LicenseError> { unimplemented!() }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claims {                       // DEC-136: không tên, không email, không hash email
    pub v: u8,
    pub lid: String,                      // ULID
    pub kid: String,
    pub edition: Edition,
    pub features: Vec<Feature>,
    pub max_major: u16,
    pub seats: u8,
    pub issued: String,                   // YYYY-MM-DD
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edition { Personal, Studio, Beta, Edu }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature { Core, AiRetouch, Batch, PresetPack }

// ───────── Xác minh ─────────
pub struct KeyRing { /* kid -> ed25519_dalek::VerifyingKey */ }
impl KeyRing {
    pub fn issuer_builtin() -> Self { unimplemented!() }      // k1, k2 (+ kt khi feature "test-keys")
    pub fn activation_builtin() -> Self { unimplemented!() }  // a1, a2 (+ at khi feature "test-keys")
}
/// verify_strict + canonical check + schema + max_major >= app_major (REQ-D04-02).
pub fn verify(text: &LicenseText, keys: &KeyRing, app_major: u16) -> Result<Claims, LicenseError> { unimplemented!() }

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LicenseError {
    #[error("format")] Format,
    #[error("signature")] Signature,
    #[error("unknown_key")] UnknownKey,
    #[error("non_canonical")] NonCanonical,
    #[error("wrong_major")] WrongMajor,
    #[error("revoked")] Revoked,
    #[error("storage")] Storage,
}
impl LicenseError {
    /// Giá trị `reason` trong IpcError.details của E_LICENSE_INVALID.
    pub fn reason(&self) -> &'static str { unimplemented!() }
}

// ───────── Dùng thử (REQ-D04-05/06) ─────────
pub trait KvStore { fn get(&self, k: &str) -> Option<Vec<u8>>; fn put(&self, k: &str, v: &[u8]) -> Result<(), LicenseError>; }
pub trait Clock { fn now(&self) -> SystemTime; }
pub struct TrialStore<F: KvStore, R: KvStore> { pub file: F, pub registry: R, pub hmac_key: [u8; 32] }
pub struct TrialInfo { pub start: SystemTime, pub last_seen: SystemTime, pub days_left: u8, pub tamper_detected: bool }
impl<F: KvStore, R: KvStore> TrialStore<F, R> {
    pub const TRIAL_DAYS: u8 = 14;
    pub const CLOCK_BACK_TOLERANCE_H: u64 = 48;
    pub fn load_or_start(&self, clock: &dyn Clock) -> TrialInfo { unimplemented!() }
}

// ───────── Trạng thái & chính sách xuất ─────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseState { Trial, Licensed, TrialExpired, Revoked }

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ExportPolicy { pub watermark: Option<WatermarkSpec>, pub max_long_edge_px: Option<u32> }
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WatermarkSpec {
    pub text_key: &'static str,           // "common.license.watermark_text" (dịch theo locale lúc xuất)
    pub corner: Corner,                   // BottomRight
    pub max_height_frac_short_edge: f32,  // 0.03
    pub opacity: f32,                     // 0.40
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum Corner { BottomRight }
/// TrialExpired và Revoked có cùng watermark; max_long_edge_px luôn là None ở 1.0.
pub fn export_policy(state: LicenseState) -> ExportPolicy { unimplemented!() }

pub struct LicenseStatus {
    pub state: LicenseState,
    pub claims: Option<Claims>,
    pub trial_days_left: Option<u8>,
    pub activated: bool,                  // có token khớp máy (ràng buộc mềm, không đổi tính năng)
    pub export_policy: ExportPolicy,
}

// ───────── Kích hoạt (DEC-138, DEC-139) ─────────
/// base32 RFC4648 (A–Z2–7, không padding) của HMAC-SHA256(key="literaw-act-v1"‖lid, msg=MachineGuid lowercase), 26 ký tự.
pub fn machine_hash(lid: &str, machine_guid: &str) -> String { unimplemented!() }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivationClaims { pub v: u8, pub lid: String, pub mh: String, pub akid: String, pub iat: String }
/// "LRT1.<p>.<s>"; Ok chỉ khi chữ ký đúng (activation KeyRing), lid == license.lid và mh == machine hiện tại.
pub fn verify_token(token: &str, keys: &KeyRing, license: &Claims, mh: &str) -> Result<ActivationClaims, LicenseError> { unimplemented!() }

/// Mã LRQ1 dài đúng 88 ký tự (trần 96), theo plan §2.5.
/// Thứ tự bit cao trước: ULID 128 bit, đủ 130 bit từ 26 ký tự RFC 4648 của `mh`,
/// nonce 64 bit, app_major 8 bit, CRC-16/CCITT-FALSE 16 bit. Tính CRC trên
/// 330 bit dữ liệu nối thêm 6 bit 0, rồi nối CRC trực tiếp vào 330 bit gốc.
/// Sau tiền tố "LRQ1-" là 14 nhóm Crockford base32 chữ hoa, mỗi nhóm 5 ký tự,
/// ngăn cách bằng "-". Bốn bit đệm 0 ở cuối giới hạn ký tự cuối là '0' hoặc 'G'.
pub struct OfflineRequest { pub lid_bytes: [u8; 16], pub mh: String, pub nonce: [u8; 8], pub app_major: u8 }
impl OfflineRequest {
    pub fn encode(&self) -> String { unimplemented!() }
    /// Trả `Format` nếu sai độ dài, tiền tố, nhóm, bảng chữ cái, bit đệm hoặc CRC.
    /// Khôi phục đủ 26 ký tự RFC 4648 của `mh`.
    pub fn decode(code: &str) -> Result<Self, LicenseError> { unimplemented!() }
}
/// "LRA1-…" = token LRT1 mã hóa Crockford base32 có nhóm; decode -> verify_token.
pub fn decode_offline_response(code: &str) -> Result<String, LicenseError> { unimplemented!() }

// ───────── CRL (DEC-140) ─────────
pub struct Crl { pub issued: String, pub lids: std::collections::BTreeSet<String> }
pub fn verify_crl(signed: &str, issuer: &KeyRing) -> Result<Crl, LicenseError> { unimplemented!() }
