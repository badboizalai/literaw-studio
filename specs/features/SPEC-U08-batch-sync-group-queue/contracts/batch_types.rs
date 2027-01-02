//! SPEC-U08 — kiểu hợp đồng hàng loạt, Approved (CHG-0065). Bản tham chiếu; nguồn sự thật là Rust trong
//! `crates/literaw-app/src/batch/` (DEC-012), TS sinh bằng tauri-specta. Không số 64-bit qua IPC (DEC-162).

use serde::{Deserialize, Serialize};

pub type ImageId = String; // "i" + 32 hex (`literaw_io::library::image_id`, DEC-044)
/// = `jobId` (`j_<16 base32>`, SPEC-F04) của job tạo ra lô; ghi vào `meta.last_batch_id` (REQ-P13-41).
pub type BatchId = String;
pub type FaceGroupId = String; // ổn định qua các lần gom lại (v1.x)

/// Số ảnh đích tối đa một lệnh: giữ request ≤ 64 KB (REQ-F04-08). Vượt ⇒ `E_INVALID_ARG{path:"targets"}`.
pub const MAX_TARGETS: usize = 1500;
/// Tổng số dòng tối đa trong các danh sách của `SyncReport`: giữ `job://done` ≤ 16 KB.
pub const MAX_REPORT_ITEMS: usize = 100;

/// contracts/copy-groups.md (DEC-105)
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "snake_case")]
pub enum CopyGroup {
    Tone,
    Color,
    Look,
    Detail,
    Effects,
    Wb,
    Optics,
    CropAspect,
    Crop,
    Masks,
    Retouch,
    Liquify,
}

/// Bản chụp giá trị tuyệt đối của các path thuộc nhóm đã chọn. Chỉ ở trong core, không qua IPC.
#[derive(Clone, Debug)]
pub struct SettingsClipboard {
    pub source_image: ImageId,
    pub groups: Vec<CopyGroup>,
    pub values: serde_json::Map<String, serde_json::Value>, // JSON Pointer → giá trị
}

/// Kết quả `batch_copy`.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CopyResult {
    pub groups: Vec<CopyGroup>,
    pub paths: u32,
    /// Mask có cọ hoặc `face_ref`, không chép được.
    pub skipped_masks: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PasteRequest {
    pub targets: Vec<ImageId>,
    /// Vắng = mọi nhóm trong clipboard.
    pub groups: Option<Vec<CopyGroup>>,
    pub liquify_confirmed: bool,
    pub retouch_scale: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SyncRequest {
    pub source: ImageId,
    pub targets: Vec<ImageId>,
    pub groups: Vec<CopyGroup>,
    /// Bắt buộc true để áp nhóm `liquify` (REQ-U08-08).
    pub liquify_confirmed: bool,
    /// Hệ số Amount retouch cho cả lô (REQ-U08-18); 0.0..=1.5, vắng = 1.0.
    pub retouch_scale: Option<f32>,
}

/// Kết quả `batch_paste`, `batch_sync`, `batch_undo`, `batch_match`.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BatchStarted {
    pub job_id: String,
    pub batch_id: BatchId,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    Readonly,
    NewerSchema,
    Locked,           // cả ảnh
    EditedAfterBatch, // chỉ hoàn tác lô
    OrientationMismatch,
    TooManyMasks, // chỉ nhóm `crop` / `masks`
    NoFace,
    FaceAnalysisUnavailable, // chỉ nhóm retouch
    BlemishUnsupported,     // các lớp retouch khác vẫn áp
    AmbiguousFace, // chỉ nhóm `retouch` / `liquify`
    Clipped,
    Extreme,
    NoNeutral, // chỉ `batch.match`, cả ảnh
}

/// Khớp phơi sáng/WB theo ảnh tham chiếu (REQ-U08-28…31, FR-136, DEC-150). Giá trị ghi là tuyệt đối.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MatchRequest {
    pub reference: ImageId,
    pub targets: Vec<ImageId>,
    pub exposure: bool, // giải `exposure.ev`
    pub wb: bool,       // giải `wb.mode=custom`, `wb.temp_k`, `wb.tint`
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SkipItem {
    pub image_id: ImageId,
    pub reason: SkipReason,
    /// Vắng = cả ảnh không đổi; có = chỉ nhóm này không áp, các nhóm khác vẫn áp.
    pub group: Option<CopyGroup>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FailItem {
    pub image_id: ImageId,
    pub code: String, /* ErrorCode */
}

/// `summary` của `job://done`. Các `*_count` luôn đủ; danh sách cắt theo `MAX_REPORT_ITEMS`.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub batch_id: BatchId,
    /// Ảnh đã áp, gồm ảnh vốn đã giống (không ghi, không thêm entry History).
    pub ok: u32,
    pub skipped_count: u32,
    pub failed_count: u32,
    pub limited_count: u32,
    pub skipped: Vec<SkipItem>,
    pub failed: Vec<FailItem>,
    /// Ảnh có giá trị retouch bị R06 kẹp.
    pub limited: Vec<ImageId>,
    pub ms: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AutoSyncState {
    pub enabled: bool,
    pub primary: Option<ImageId>,
    pub targets: u32,
    pub groups: Vec<CopyGroup>,
}

// ───────── Nhóm theo người (REQ-U08-12…17) — hoãn v1.x (CHG-0065), không hiện thực ở v1 ─────────
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FaceGroup {
    pub group_id: FaceGroupId,
    /// None → UI hiển thị "Người n" (`batch.faces.group_default_name`). Văn bản người dùng; không log.
    pub label: Option<String>,
    pub image_ids: Vec<ImageId>,
    pub cover_face: (ImageId, String /* faceId M03 */),
    pub hidden: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FaceGroupingResult {
    pub folder_id: String,
    pub model: String, // id@version
    pub groups: Vec<FaceGroup>,
    /// Ảnh không có mặt chính (≥ 2 mặt tương đương) hoặc không có mặt.
    pub multi_or_none: Vec<ImageId>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum FaceGroupEdit {
    Rename {
        group_id: FaceGroupId,
        label: String,
    },
    Merge {
        into: FaceGroupId,
        from: FaceGroupId,
    },
    Move {
        image_id: ImageId,
        to: FaceGroupId,
    },
    Hide {
        group_id: FaceGroupId,
        hidden: bool,
    },
}

// ───────── Hàng đợi (REQ-U08-19…25, DEC-110) ─────────
// `JobId`, `JobKind`, `JobState`, `JobPauseReason`, `QueuedJob`, `JobQueueState` đã merge ở
// `crates/literaw-app/src/ipc/jobs.rs` (SPEC-F04, T-F04-06); U08 dùng lại, không khai báo lại.
// `position` đếm từ 0 (UI hiện +1); `max_concurrent_exports` = `DEFAULT_MAX_CONCURRENT_EXPORTS` = 1.
