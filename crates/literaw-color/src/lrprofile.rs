//! `.lrprofile.json` — internal camera profile (SPEC-P04 REQ-P04-07, plan §3.6).
//! Contract: `specs/features/SPEC-P04-color-pipeline/contracts/lrprofile.schema.json`.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ColorError;

/// Only `schema_version` 1 is understood.
pub const SCHEMA_VERSION: u32 = 1;

pub type Mat3 = [[f64; 3]; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProfileSource {
    Builtin,
    Lrprofile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CameraMatch {
    pub make: String,
    pub model: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Matrices {
    #[serde(default)]
    pub cm1: Option<Mat3>,
    #[serde(default)]
    pub cm2: Option<Mat3>,
    #[serde(default)]
    pub fm1: Option<Mat3>,
    #[serde(default)]
    pub fm2: Option<Mat3>,
    #[serde(default)]
    pub illum1_cct: Option<f64>,
    #[serde(default)]
    pub illum2_cct: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TableEncoding {
    Linear,
    SrgbGamma,
}

/// Hue/sat (or look) table; `data_b64` is f32 LE, not decoded at this layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub hue_divs: u8,
    pub sat_divs: u8,
    pub val_divs: u8,
    pub encoding: TableEncoding,
    pub data_b64: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LrProfile {
    #[schemars(extend("const" = 1))]
    pub schema_version: u32,
    pub id: String,
    pub name_key: String,
    pub source: ProfileSource,
    #[serde(default)]
    pub camera_match: Vec<CameraMatch>,
    #[serde(default)]
    pub matrices: Option<Matrices>,
    #[serde(default)]
    pub hsm: Option<Table>,
    #[serde(default)]
    pub look: Option<Table>,
    #[serde(default)]
    pub base_ev_offset: f32,
    pub license: String,
    pub provenance: String,
}

impl LrProfile {
    /// Parse and validate untrusted bytes (user file or builtin asset).
    pub fn from_json(bytes: &[u8]) -> Result<Self, ColorError> {
        let p: Self =
            serde_json::from_slice(bytes).map_err(|_| ColorError::ProfileInvalid("json"))?;
        p.validate()?;
        Ok(p)
    }

    pub fn validate(&self) -> Result<(), ColorError> {
        let bad = ColorError::ProfileInvalid;
        if self.schema_version != SCHEMA_VERSION {
            return Err(bad("schema_version"));
        }
        if !valid_id(&self.id) {
            return Err(bad("id"));
        }
        if !valid_name_key(&self.name_key) {
            return Err(bad("name_key"));
        }
        if !self.base_ev_offset.is_finite() || !(-2.0..=2.0).contains(&self.base_ev_offset) {
            return Err(bad("base_ev_offset"));
        }
        if self.camera_match.len() > 64 {
            return Err(bad("camera_match"));
        }
        if self.license.is_empty() || self.provenance.is_empty() {
            return Err(bad("license_provenance"));
        }
        if let Some(m) = &self.matrices {
            for mat in [m.cm1, m.cm2, m.fm1, m.fm2].into_iter().flatten() {
                if !mat.iter().flatten().all(|v| v.is_finite()) {
                    return Err(bad("matrices"));
                }
            }
            for cct in [m.illum1_cct, m.illum2_cct].into_iter().flatten() {
                if !(1667.0..=100_000.0).contains(&cct) {
                    return Err(bad("illum_cct"));
                }
            }
        }
        for t in [&self.hsm, &self.look].into_iter().flatten() {
            let ok = (1..=90).contains(&t.hue_divs)
                && (2..=30).contains(&t.sat_divs)
                && (1..=30).contains(&t.val_divs);
            if !ok {
                return Err(bad("table_dims"));
            }
        }
        Ok(())
    }
}

/// Pattern: `camera_matrix | vn_neutral | vn_portrait_soft | camera_[a-z0-9_]+`.
fn valid_id(s: &str) -> bool {
    matches!(s, "camera_matrix" | "vn_neutral" | "vn_portrait_soft")
        || s.strip_prefix("camera_").is_some_and(|r| {
            !r.is_empty()
                && r.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

/// Pattern: `^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$`.
fn valid_name_key(s: &str) -> bool {
    let mut segs = s.split('.');
    let Some(first) = segs.next() else {
        return false;
    };
    let ok_chars = |seg: &str| {
        !seg.is_empty()
            && seg
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    if !first.starts_with(|c: char| c.is_ascii_lowercase()) || !ok_chars(first) {
        return false;
    }
    let rest: Vec<&str> = segs.collect();
    !rest.is_empty() && rest.iter().all(|seg| ok_chars(seg))
}
