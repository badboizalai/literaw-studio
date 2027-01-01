//! Contract types (SPEC-R06 `contracts/guardrail_types.rs`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{features::FeatureMetrics, liquify::LiquifyMetrics, skin::metrics::SkinMetrics};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rule {
    G01,
    G02,
    G03,
    G04,
    G05,
    G06,
    G07,
    G08,
    G09,
    G10,
    G11,
    G12,
    G13,
}

impl Rule {
    pub const ALL: [Self; 13] = [
        Self::G01,
        Self::G02,
        Self::G03,
        Self::G04,
        Self::G05,
        Self::G06,
        Self::G07,
        Self::G08,
        Self::G09,
        Self::G10,
        Self::G11,
        Self::G12,
        Self::G13,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Yellow,
    Red,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Natural,
    RestoreTexture,
    ReduceToLimit,
    ProtectLines,
    Why,
    Dismiss,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LimitSource {
    Auto,
    Preset,
    Sync,
    Natural,
    Manual,
}

#[derive(Debug, Clone)]
pub struct FaceInputs {
    /// M03 id, 16 lowercase hex digits.
    pub face_id: String,
    pub skin: Option<SkinMetrics>,
    pub features: Option<FeatureMetrics>,
    pub liquify: Option<LiquifyMetrics>,
    /// `None` without a sample or with chroma < 0.02 (guardrail-rules §5).
    pub skin_line_dev_deg: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct BatchEvent {
    /// Graduation images that qualify after the batch was applied.
    pub qualifying_images: u32,
}

#[derive(Debug, Clone)]
pub struct GuardInputs {
    pub faces: Vec<FaceInputs>,
    /// P02 `/effects/grain/amount`, 0..100.
    pub grain_amount: Option<u8>,
    pub image_line_bend_count: Option<u32>,
    pub batch: Option<BatchEvent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyCtxCaps {
    pub face: f32,
    pub eye: f32,
    /// Data only in v1.
    pub body: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedContext {
    /// One of the 15 profile ids, or `none`.
    pub id: String,
    /// 0..3
    pub retouch_level: u8,
    /// 0..70
    pub smoothing_pct: f32,
    pub liquify_max_pct: LiquifyCtxCaps,
    /// G-05 warning threshold.
    pub max_delta_l: f32,
    /// 0..3, not the grain amount.
    pub grain_level: u8,
    pub rules_enabled: BTreeMap<Rule, bool>,
    /// For example `G10.min_images`.
    pub overrides: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MessageParam {
    Text(String),
    Number(f32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Warning {
    pub rule: Rule,
    pub severity: Severity,
    pub face_id: Option<String>,
    pub metric: String,
    pub value: f32,
    pub threshold: f32,
    /// `common.warning.guard_g03`
    pub message_key: String,
    /// ICU arguments: `{x}`, `{part}`.
    pub params: BTreeMap<String, MessageParam>,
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
    /// In-memory JSON Pointer.
    pub path: String,
    pub requested: i32,
    pub applied: i32,
    pub reason_key: String,
    pub rule: Option<Rule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitReport {
    pub source: LimitSource,
    pub items: Vec<LimitItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterBars {
    pub skin: Option<f32>,
    pub shape: Option<f32>,
    pub color: Option<f32>,
    pub features: Option<f32>,
}

pub trait GuardrailEngine: Send + Sync {
    fn evaluate(
        &self,
        inputs: &GuardInputs,
        ctx: &ResolvedContext,
        state: &GuardState,
    ) -> (Vec<Warning>, GuardState);
    fn meter(&self, inputs: &FaceInputs, ctx: &ResolvedContext) -> (MeterBars, Option<f32>);
}

pub const TRS_MIN_BY_LEVEL: [f32; 4] = crate::skin::TRS_MIN;
pub const HYST_TRS: f32 = 0.02;
pub const HYST_PCT: f32 = 0.3;
pub const HYST_DL: f32 = 0.5;
pub const HYST_DEG: f32 = 1.0;
pub const DEBOUNCE_MS: u32 = 150;
