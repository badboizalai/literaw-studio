//! SPEC-U08 batch contract types (contracts/batch_types.rs). People grouping is deferred to v1.x
//! (CHG-0065); job queue types live in `crate::ipc::jobs`.

mod apply;
pub(crate) mod autosync;
pub mod groups;
mod masks;
mod match_ref;
mod plan;
mod retouch;

use serde::{Deserialize, Serialize};

pub(crate) use apply::sidecar_code;
pub use apply::{BatchHistory, BatchTarget, apply_sync};
pub use groups::{CopyGroup, copy_group_of};
pub use match_ref::{MatchProxy, MatchProxyError, MatchValues, ReferenceStats, match_plan};
pub(crate) use plan::plan_sync_with_retouch;
pub use plan::{PlanError, SyncTarget, plan_sync};
pub(crate) use retouch::{
    DEFAULT_RETOUCH_SCALE, LiquifyPreview, RetouchFace, RetouchTarget, faces_from_set,
    preview_liquify, resolve_context, validate_retouch_scale,
};

pub type ImageId = String; // "i" + 32 hex (`literaw_io::library::image_id`, DEC-044)
/// = `jobId` of the job that made the batch; written to `meta.last_batch_id` (REQ-P13-41).
pub type BatchId = String;

/// Max targets per command, keeps the request ≤ 64 KB (REQ-F04-08).
pub const MAX_TARGETS: usize = 1500;
/// Max rows across the `SyncReport` lists, keeps `job://done` ≤ 16 KB.
pub const MAX_REPORT_ITEMS: usize = 100;

/// Absolute values of the paths in the chosen groups. Core only, never crosses IPC.
#[derive(Clone, Debug)]
pub struct SettingsClipboard {
    pub source_image: ImageId,
    pub groups: Vec<CopyGroup>,
    pub values: serde_json::Map<String, serde_json::Value>, // JSON Pointer → value
}

/// Result of `batch_copy`.
#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CopyResult {
    pub groups: Vec<CopyGroup>,
    pub paths: u32,
    /// Brush or `face_ref` masks, which cannot be copied.
    pub skipped_masks: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PasteRequest {
    pub targets: Vec<ImageId>,
    /// Absent = every group in the clipboard.
    pub groups: Option<Vec<CopyGroup>>,
    pub liquify_confirmed: bool,
    pub retouch_scale: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncRequest {
    pub source: ImageId,
    pub targets: Vec<ImageId>,
    pub groups: Vec<CopyGroup>,
    /// Must be true to apply the `liquify` group (REQ-U08-08).
    pub liquify_confirmed: bool,
    /// Retouch Amount factor for the whole batch (REQ-U08-18); 0.0..=1.5, absent = 1.0.
    pub retouch_scale: Option<f32>,
}

/// Result of `batch_paste`, `batch_sync`, `batch_undo`, `batch_match`.
#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BatchStarted {
    pub job_id: String,
    pub batch_id: BatchId,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    Readonly,
    NewerSchema,
    Locked,           // whole image
    EditedAfterBatch, // batch undo only
    OrientationMismatch,
    TooManyMasks, // `crop` / `masks` group only
    NoFace,
    FaceAnalysisUnavailable, // `retouch` group only
    BlemishUnsupported,      // other `retouch` layers still apply
    AmbiguousFace,           // `retouch` / `liquify` group only
    Clipped,
    Extreme,
    NoNeutral, // `batch.match` only, whole image
}

/// Exposure/WB match against a reference image (REQ-U08-28…31, DEC-150); written values are absolute.
#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct MatchRequest {
    pub reference: ImageId,
    pub targets: Vec<ImageId>,
    pub exposure: bool, // solve `exposure.ev`
    pub wb: bool,       // solve `wb.mode=custom`, `wb.temp_k`, `wb.tint`
}

#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SkipItem {
    pub image_id: ImageId,
    pub reason: SkipReason,
    /// Absent = the whole image is unchanged; present = only this group was not applied.
    pub group: Option<CopyGroup>,
}

#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FailItem {
    pub image_id: ImageId,
    pub code: String, // ErrorCode
}

/// `summary` of `job://done`. Counts are complete; lists are cut at `MAX_REPORT_ITEMS`.
#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub batch_id: BatchId,
    /// Applied images, including already-identical ones (not written, no History entry).
    pub ok: u32,
    pub skipped_count: u32,
    pub failed_count: u32,
    pub limited_count: u32,
    pub skipped: Vec<SkipItem>,
    pub failed: Vec<FailItem>,
    /// Images whose retouch values were clamped by R06.
    pub limited: Vec<ImageId>,
    pub ms: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AutoSyncState {
    pub enabled: bool,
    pub primary: Option<ImageId>,
    pub targets: u32,
    pub groups: Vec<CopyGroup>,
}
