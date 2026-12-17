//! SPEC-U08 — kiểu hợp đồng hàng loạt (bản phác thảo để review; nguồn sự thật Rust theo DEC-012,
//! schema/TS sinh bằng schemars + tauri-specta). Không phải mã sản phẩm.

use serde::{Deserialize, Serialize};

pub type ImageId = String; // "i" + blake3(đường dẫn chuẩn hoá) — DEC-044
pub type JobId = String;
pub type BatchId = String; // ulid
pub type FaceGroupId = String; // ulid, ổn định qua các lần gom lại

/// contracts/copy-groups.md (DEC-105)
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "snake_case")]
pub enum CopyGroup { Tone, Color, Look, Detail, Effects, Wb, Optics, CropAspect, Crop, Masks, Retouch, Liquify }

/// Bản chụp giá trị tuyệt đối của các path thuộc nhóm đã chọn (canonical JSON).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SettingsClipboard {
    pub source_image: ImageId,
    pub source_params_version: u64,
    pub groups: Vec<CopyGroup>,
    pub values: serde_json::Map<String, serde_json::Value>, // JSON Pointer → giá trị
    pub params_schema_version: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum SyncSource { Clipboard, Image { image_id: ImageId } }

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SyncRequest {
    pub source: SyncSource,
    pub targets: Vec<ImageId>,
    pub groups: Vec<CopyGroup>,
    /// Bắt buộc true để áp nhóm `liquify` (REQ-U08-08).
    pub liquify_confirmed: bool,
    /// Hệ số Amount retouch theo ảnh (retouch theo nhóm, REQ-U08-18); 0.0..=1.5, mặc định 1.0.
    pub retouch_scale: Option<std::collections::BTreeMap<ImageId, f32>>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason { Readonly, NewerSchema, Locked, NoFace, OrientationMismatch, EditedAfterBatch, Io, Clipped, Extreme, NoNeutral }

/// Khớp phơi sáng/WB theo ảnh tham chiếu (REQ-U08-28…31, FR-136, DEC-150). Giá trị ghi là tuyệt đối.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MatchRequest {
    pub reference: ImageId,
    pub targets: Vec<ImageId>,
    pub exposure: bool, // giải `exposure.ev`
    pub wb: bool,       // giải `wb.mode=custom`, `wb.temp_k`, `wb.tint`
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SyncReport {
    pub batch_id: BatchId,
    pub ok: u32,
    pub skipped: Vec<(ImageId, SkipReason)>,
    pub failed: Vec<(ImageId, String /* ErrorCode */)>,
    /// Ảnh có giá trị retouch bị R06 kẹp (LimitReport rút gọn).
    pub limited: Vec<ImageId>,
    pub ms: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AutoSyncState { pub enabled: bool, pub primary: Option<ImageId>, pub targets: u32, pub groups: Vec<CopyGroup> }

// ───────── Nhóm theo người (REQ-U08-12…17) ─────────
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FaceGroup {
    pub group_id: FaceGroupId,
    /// None → UI hiển thị "Người n" (`batch.faces.group_default_name`). Văn bản người dùng; không log.
    pub label: Option<String>,
    pub image_ids: Vec<ImageId>,
    pub cover_face: (ImageId, u32 /* faceId M03 */),
    pub hidden: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FaceGroupingResult {
    pub folder_id: String,
    pub model: String, // id@version
    pub groups: Vec<FaceGroup>,
    /// Ảnh không có mặt chính (≥ 2 mặt tương đương) hoặc không có mặt.
    pub multi_or_none: Vec<ImageId>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FaceGroupEdit {
    Rename { group_id: FaceGroupId, label: String },
    Merge { into: FaceGroupId, from: FaceGroupId },
    Move { image_id: ImageId, to: FaceGroupId },
    Hide { group_id: FaceGroupId, hidden: bool },
}

// ───────── Hàng đợi (REQ-U08-19…25, DEC-110) ─────────
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum JobState { Queued, Running, Paused, Done, Failed, Cancelled }

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct QueuedJob {
    pub job_id: JobId,
    pub kind: String, // "export.batch" | "batch.sync" | "batch.face_group"
    pub state: JobState,
    pub position: Option<u32>, // chỉ khi Queued
    pub done: u32,
    pub total: u32,
    pub eta_s: Option<u32>,
    pub errors: Vec<(ImageId, String)>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct JobQueueState { pub jobs: Vec<QueuedJob>, pub max_concurrent_exports: u8 /* = 1 ở 1.0 */ }
