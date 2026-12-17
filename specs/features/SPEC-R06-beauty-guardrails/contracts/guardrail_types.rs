//! SPEC-R06 — kiểu dữ liệu hợp đồng cho engine rào chắn thẩm mỹ.
//! Bản phác hợp đồng (không biên dịch trong CI); triển khai tại
//! `crates/retouch/src/guard/`.

use serde::{Deserialize, Serialize};

use crate::retouch::face_ref::FaceRef; // DEC-034
use crate::retouch::skin::SkinMetrics; // SPEC-R01 skin-common §5
use crate::retouch::features::FeatureMetrics; // SPEC-R04
use crate::retouch::liquify::{LiquifyMetrics, Caps}; // SPEC-R05

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rule { G01, G02, G03, G04, G05, G06, G07, G08, G09, G10, G11, G12, G13 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity { Info, Yellow, Red }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action { Natural, RestoreTexture, ReduceToLimit, ProtectLines, Why, Dismiss, DisableForContext }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LimitSource { Auto, Preset, Sync, Natural, Manual }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceInputs {
    pub face_ref: FaceRef,
    pub skin: Option<SkinMetrics>,
    pub features: Option<FeatureMetrics>,
    pub liquify: Option<LiquifyMetrics>,
    /// `None` khi chroma < 0.02 (guardrail-rules §5).
    pub skin_line_dev_deg: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchEvent { pub op: String, pub n_images: u32, pub max_level: u8 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardInputs {
    pub faces: Vec<FaceInputs>,          // ≤ 16 cho ngân sách
    pub grain_amount: Option<u8>,        // SPEC-L03, 0..100
    pub image_line_bend_count: u32,
    pub batch: Option<BatchEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquifyCtxCaps { pub face: f32, pub eye: f32, pub body: f32 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedContext {
    pub id: String,                      // 15 id hoặc "none"
    pub retouch_level: u8,               // 0..3
    pub smoothing_pct: u8,               // 0..70
    pub liquify_max_pct: LiquifyCtxCaps,
    pub max_delta_l: f32,
    pub grain_level: u8,
    pub rules_enabled: std::collections::BTreeMap<Rule, bool>,
    pub overrides: std::collections::BTreeMap<String, f32>, // "G03.red" → 12.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub rule: Rule,
    pub severity: Severity,
    pub face_ref: Option<FaceRef>,
    pub metric: &'static str,            // vd. "eye_pct"
    pub value: f32,
    pub threshold: f32,
    pub message_key: String,             // "retouch.guard.g03.message"
    pub params: std::collections::BTreeMap<String, String>, // ICU: {x}, {part}
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GuardState {
    /// Cảnh báo đang hiện (cho trễ).
    pub active: Vec<(Rule, Option<u32>, Severity)>,
    /// (rule, face_id) → severity đã bỏ qua.
    pub dismissed: Vec<(Rule, Option<u32>, Severity)>,
    pub dragging: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimitItem {
    pub face_ref: Option<FaceRef>,
    pub path: String,                    // "skin.amount", "liquify.eye"
    pub requested: i32,
    pub applied: i32,
    pub reason_key: String,              // "retouch.guard.limit.reason_context_cap"
    pub rule: Option<Rule>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LimitReport { pub source: Option<LimitSource>, pub items: Vec<LimitItem> }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeterBars { pub skin: f32, pub shape: f32, pub color: f32, pub features: f32 }

pub trait GuardrailEngine: Send + Sync {
    /// Thuần, xác định (REQ-R06-01). Trả danh sách đã sắp xếp + trạng thái mới.
    fn evaluate(&self, inputs: &GuardInputs, ctx: &ResolvedContext, state: &GuardState)
        -> (Vec<Warning>, GuardState);
    /// Panel + `plastic` (REQ-R06-23).
    fn meter(&self, inputs: &FaceInputs, ctx: &ResolvedContext) -> (MeterBars, f32);
    /// Nguồn `Manual` ⇒ trả nguyên `requested`, báo cáo rỗng (REQ-R06-20).
    fn limit<P: Clone>(&self, source: LimitSource, requested: &P, ctx: &ResolvedContext,
        caps: &Caps) -> (P, LimitReport);
}

pub trait ContextResolver: Send + Sync {
    fn resolve(&self, id: &str) -> (ResolvedContext, Vec<String> /* lỗi kẹp */);
}

/// Ngưỡng TRS tối thiểu theo level 0..3 (DEC-071); G-01 dùng 0.9 × TRS_MIN_BY_LEVEL[L_ref], L_ref ≥ 1.
pub const TRS_MIN_BY_LEVEL: [f32; 4] = [1.00, 0.75, 0.55, 0.40];
pub const HYST_TRS: f32 = 0.02;
pub const HYST_PCT: f32 = 0.3;
pub const HYST_DL: f32 = 0.5;
pub const HYST_DEG: f32 = 1.0;
pub const DEBOUNCE_MS: u32 = 150;
