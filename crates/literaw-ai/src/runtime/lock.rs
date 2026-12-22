//! `models/models.lock.json`: the F00 schema plus the v2 delta (CHG-0034).
//! Unknown fields are rejected everywhere.

use std::{collections::BTreeMap, str::FromStr};

use serde::{Deserialize, Deserializer, de::Error as _};

use super::{AiError, TensorSpec};

/// Calendar date `YYYY-MM-DD`; field order makes the derived `Ord` chronological.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl FromStr for Date {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let bad = || format!("bad date: {s}");
        let shape_ok = s.len() == 10
            && s.bytes().enumerate().all(|(i, b)| match i {
                4 | 7 => b == b'-',
                _ => b.is_ascii_digit(),
            });
        if !shape_ok {
            return Err(bad());
        }
        let date = Self {
            year: s[..4].parse().map_err(|_| bad())?,
            month: s[5..7].parse().map_err(|_| bad())?,
            day: s[8..].parse().map_err(|_| bad())?,
        };
        let leap = date.year.is_multiple_of(4)
            && (!date.year.is_multiple_of(100) || date.year.is_multiple_of(400));
        let days = match date.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => 28 + u8::from(leap),
            _ => return Err(bad()),
        };
        if date.day == 0 || date.day > days {
            return Err(bad());
        }
        Ok(date)
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?.parse().map_err(D::Error::custom)
    }
}

fn sha256_hex<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
    let s = String::deserialize(d)?;
    let bad = || D::Error::custom("sha256 must be 64 lowercase hex digits");
    if s.len() != 64 || !s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(bad());
    }
    let mut out = [0; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| bad())?;
    }
    Ok(out)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelLock {
    pub schema_version: u32,
    /// Strictly increasing per release, against rollback (REQ-M02-05). Required in v2.
    pub lock_seq: Option<u64>,
    pub min_app_version: Option<String>,
    pub generated_by: String,
    #[serde(default)]
    pub blocklist: Vec<BlocklistRule>,
    pub models: Vec<LockEntry>,
}

impl ModelLock {
    /// Accepts v1 (dev lock) and v2. This checks shape only: signature and
    /// license gate are separate steps.
    ///
    /// # Errors
    /// [`AiError::Lock`] on bad JSON, unknown fields or a bad version/`lock_seq`.
    pub fn parse(bytes: &[u8]) -> Result<Self, AiError> {
        let lock: Self = serde_json::from_slice(bytes).map_err(|e| AiError::Lock(e.to_string()))?;
        match (lock.schema_version, lock.lock_seq) {
            (1, None) | (1 | 2, Some(1..)) => Ok(lock),
            (v, seq) => Err(AiError::Lock(format!(
                "schema_version {v} with lock_seq {seq:?}"
            ))),
        }
    }
}

/// GPU/driver combination excluded from GPU inference (REQ-M02-11).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlocklistRule {
    pub vendor_id: String,
    #[serde(default)]
    pub device_ids: Vec<String>,
    pub driver_min: Option<String>,
    pub driver_max: Option<String>,
    pub precision: Option<BlockedPrecision>,
    #[serde(default)]
    pub models: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockedPrecision {
    Fp16,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Verdict {
    Green,
    Yellow,
    Red,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockEntry {
    pub id: String,
    pub version: String,
    pub task: String,
    pub source: Source,
    pub licenses: Licenses,
    pub verdict: Verdict,
    pub commercial: Commercial,
    pub approval: Option<Approval>,
    pub files: Vec<LockFile>,
    pub notice_files: Vec<String>,
    pub attribution: Option<String>,
    pub ship: bool,
    pub dev_only: bool,
    #[serde(default)]
    pub revoked: bool,
    pub revoked_reason_key: Option<String>,
    #[serde(default)]
    pub classes: Vec<String>,
    pub pre_post_impl: Option<String>,
    pub io: Option<ModelIo>,
    pub requirements: Option<Requirements>,
    #[serde(default)]
    pub spec_refs: Vec<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub url: String,
    pub upstream_version: Option<String>,
    pub retrieved_on: Date,
}

/// Optional so the gate can report a missing license instead of a parse error.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Licenses {
    pub code: Option<License>,
    pub weights: Option<License>,
    pub dataset: Option<License>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct License {
    pub id: String,
    pub evidence: Vec<Evidence>,
    pub commercial_ok: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    #[serde(rename = "ref")]
    pub reference: String,
    pub grade: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Commercial {
    Yes,
    Conditional,
    No,
}

/// Written Legal/PO approval of a YELLOW model.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub by: String,
    pub on: Date,
    #[serde(rename = "ref")]
    pub reference: String,
    pub expires: Option<Date>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockFile {
    pub name: String,
    #[serde(deserialize_with = "sha256_hex")]
    pub sha256: [u8; 32],
    pub size: u64,
    pub format: String,
    pub precision: Option<Precision>,
    pub derived_from: Option<String>,
    pub conversion: Option<String>,
    /// Path under the models host; absent means the file cannot be downloaded.
    pub url_path: Option<String>,
    #[serde(default)]
    pub bundled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Precision {
    Fp32,
    Fp16,
    Int8,
    Mixed,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelIo {
    pub inputs: Vec<TensorSpec>,
    pub outputs: Vec<TensorSpec>,
    pub norm: Option<String>,
    pub color: Option<ColorSpace>,
    pub canary: Canary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorSpace {
    Srgb8,
    SrgbLinear,
    Rec2020Linear,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Canary {
    pub seed: u64,
    pub tol_max_abs: f32,
    pub expected_sha256_cpu_fp32: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    pub min_vram_mb: Option<u32>,
    pub ram_mb: Option<u32>,
    pub opset: Option<u32>,
    pub ort_min: Option<String>,
    #[serde(default)]
    pub providers: Vec<ProviderName>,
    #[serde(default)]
    pub est_ms: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderName {
    DirectMl,
    Cpu,
}
