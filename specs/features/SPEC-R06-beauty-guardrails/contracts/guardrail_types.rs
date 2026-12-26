//! SPEC-R06 — phác hợp đồng, không biên dịch trong CI.
//! Kiểu miền tại literaw-retouch::guard; literaw-core cung cấp lớp gọi cho app.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{features::FeatureMetrics, liquify::LiquifyMetrics, skin::SkinMetrics};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rule { G01, G02, G03, G04, G05, G06, G07, G08, G09, G10, G11, G12, G13 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity { Info, Yellow, Red }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action { Natural, RestoreTexture, ReduceToLimit, ProtectLines, Why, Dismiss }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LimitSource { Auto, Preset, Sync, Natural, Manual }

#[derive(Debug, Clone)]
pub struct FaceInputs {
    pub face_id: String, // M03, 16 ký tự hex thường
    pub skin: Option<SkinMetrics>,
    pub features: Option<FeatureMetrics>,
    pub liquify: Option<LiquifyMetrics>,
    /// `None` khi thiếu mẫu hoặc chroma < 0.02 (guardrail-rules §5).
    pub skin_line_dev_deg: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct BatchEvent {
    pub qualifying_images: u32, // số ảnh graduation đạt điều kiện sau khi áp lô
}

#[derive(Debug, Clone)]
pub struct GuardInputs {
    pub faces: Vec<FaceInputs>, // ngân sách đo với 16 mặt
    pub grain_amount: Option<u8>, // P02 /effects/grain/amount, 0..100
    pub image_line_bend_count: Option<u32>,
    pub batch: Option<BatchEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyCtxCaps { pub face: f32, pub eye: f32, pub body: f32 } // body chỉ là dữ liệu v1

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedContext {
    pub id: String, // 15 id hoặc "none"
    pub retouch_level: u8, // 0..3
    pub smoothing_pct: f32, // 0..70; áp trần và làm tròn về 0 khi ghi amount R01
    pub liquify_max_pct: LiquifyCtxCaps,
    pub max_delta_l: f32, // ngưỡng cảnh báo G-05
    pub grain_level: u8, // 0..3, khác grain_amount
    pub rules_enabled: BTreeMap<Rule, bool>,
    pub overrides: BTreeMap<String, f32>, // vd. "G10.min_images"
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MessageParam { Text(String), Number(f32) }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Warning {
    pub rule: Rule,
    pub severity: Severity,
    pub face_id: Option<String>,
    pub metric: String, // vd. "eye_pct"
    pub value: f32,
    pub threshold: f32,
    pub message_key: String, // "common.warning.guard_g03"
    pub params: BTreeMap<String, MessageParam>, // ICU: {x}, {part}
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Default)]
pub struct GuardState {
    pub active: Vec<(Rule, Option<String>, Severity)>,
    pub dismissed: Vec<(Rule, Option<String>, Severity)>,
    pub seen_g09: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitItem {
    pub face_id: Option<String>,
    pub path: String, // JSON Pointer in-memory, vd. "/retouch/layers/0/params/eye_size"
    pub requested: i32,
    pub applied: i32,
    pub reason_key: String, // "common.guard.limit.reason_context_cap"
    pub rule: Option<Rule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitReport { pub source: LimitSource, pub items: Vec<LimitItem> }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterBars {
    pub skin: Option<f32>,
    pub shape: Option<f32>,
    pub color: Option<f32>,
    pub features: Option<f32>,
}

pub trait GuardrailEngine: Send + Sync {
    fn evaluate(&self, inputs: &GuardInputs, ctx: &ResolvedContext, state: &GuardState)
        -> (Vec<Warning>, GuardState);
    fn meter(&self, inputs: &FaceInputs, ctx: &ResolvedContext) -> (MeterBars, Option<f32>);
}

pub const TRS_MIN_BY_LEVEL: [f32; 4] = [1.00, 0.75, 0.55, 0.40];
pub const HYST_TRS: f32 = 0.02;
pub const HYST_PCT: f32 = 0.3;
pub const HYST_DL: f32 = 0.5;
pub const HYST_DEG: f32 = 1.0;
pub const DEBOUNCE_MS: u32 = 150;
