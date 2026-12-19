//! Canonical byte serialization and blake3 `params_hash` for `DevelopParams` (REQ-P02-05).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write;
use std::sync::OnceLock;

use serde_json::Value;

use super::DevelopParams;

/// Default quantization quantum for float leaves without an explicit schema `step` (plan §2.2).
const DEFAULT_FLOAT_QUANTUM: f64 = 1e-6;

/// All top-level section names of [`DevelopParams`], sorted lexicographically.
const ALL_SECTIONS: [&str; 21] = [
    "ai",
    "curve",
    "demosaic",
    "denoise",
    "effects",
    "exposure",
    "geometry",
    "grading",
    "heal",
    "hsl",
    "lens",
    "look",
    "masks",
    "presence",
    "profile",
    "retouch",
    "saturation",
    "sharpen",
    "tone",
    "vibrance",
    "wb",
];

/// Quantization step table mapping JSON Pointer paths to their schema `step` (REQ-P02-05).
#[derive(Debug, Clone, Default)]
pub struct StepTable {
    steps: BTreeMap<String, f64>,
}

impl StepTable {
    /// Creates an empty step table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a `step` value for a JSON Pointer path (e.g. `"/exposure/ev"` -> `0.01`).
    pub fn insert(&mut self, path: impl Into<String>, step: f64) {
        self.steps.insert(path.into(), step);
    }

    /// Returns the built-in step table matching float leaves in `params.schema.json`.
    #[must_use]
    pub fn builtin() -> &'static Self {
        static TABLE: OnceLock<StepTable> = OnceLock::new();
        TABLE.get_or_init(|| {
            let mut t = Self::new();
            for (path, step) in [
                ("/exposure/ev", 0.01),
                ("/sharpen/radius", 0.1),
                ("/geometry/crop/x", 0.0001),
                ("/geometry/crop/y", 0.0001),
                ("/geometry/crop/w", 0.0001),
                ("/geometry/crop/h", 0.0001),
                ("/geometry/crop/angle", 0.01),
                ("/geometry/perspective/rotate", 0.1),
            ] {
                t.insert(path, step);
            }
            t
        })
    }

    /// Looks up the schema `step` for a JSON Pointer path.
    #[must_use]
    pub fn step_for(&self, path: &str) -> Option<f64> {
        self.steps.get(path).copied()
    }

    /// Returns the quantization quantum (`step / 1000`, or `1e-6` when no step is registered).
    #[must_use]
    pub fn quantum_for(&self, path: &str) -> f64 {
        self.step_for(path)
            .map_or(DEFAULT_FLOAT_QUANTUM, |s| s / 1000.0)
    }
}

#[allow(clippy::cast_possible_truncation)] // valid param floats are bounded well within i64 range
fn quantize(v: f64, quantum: f64) -> i64 {
    if !v.is_finite() {
        return if v.is_nan() {
            0
        } else if v.is_sign_positive() {
            i64::MAX
        } else {
            i64::MIN
        };
    }
    let scaled = (v / quantum).round();
    if scaled == 0.0 { 0 } else { scaled as i64 }
}

fn write_canonical<W: Write>(out: &mut W, val: &Value, path: &mut String, steps: &StepTable) {
    match val {
        Value::Null => {
            let _ = out.write_all(b"null");
        }
        Value::Bool(b) => {
            let _ = out.write_all(if *b { b"true" } else { b"false" });
        }
        Value::Number(n) => {
            if let Some(step) = steps.step_for(path) {
                let q = quantize(n.as_f64().unwrap_or(0.0), step / 1000.0);
                let _ = write!(out, "{q}");
            } else if let Some(i) = n.as_i64() {
                let _ = write!(out, "{i}");
            } else if let Some(u) = n.as_u64() {
                let _ = write!(out, "{u}");
            } else if let Some(f) = n.as_f64() {
                let q = quantize(f, DEFAULT_FLOAT_QUANTUM);
                let _ = write!(out, "{q}");
            }
        }
        Value::String(s) => {
            let _ = serde_json::to_writer(out, s);
        }
        Value::Array(arr) => {
            let _ = out.write_all(b"[");
            let saved = path.len();
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    let _ = out.write_all(b",");
                }
                let _ = write!(path, "/{i}");
                write_canonical(out, item, path, steps);
                path.truncate(saved);
            }
            let _ = out.write_all(b"]");
        }
        Value::Object(map) => {
            let _ = out.write_all(b"{");
            let mut entries: Vec<(&str, &Value)> =
                map.iter().map(|(k, v)| (k.as_str(), v)).collect();
            entries.sort_unstable_by_key(|(k, _)| *k);
            let saved = path.len();
            for (i, (k, v)) in entries.into_iter().enumerate() {
                if i > 0 {
                    let _ = out.write_all(b",");
                }
                let _ = serde_json::to_writer(&mut *out, k);
                let _ = out.write_all(b":");
                path.push('/');
                path.push_str(k);
                write_canonical(out, v, path, steps);
                path.truncate(saved);
            }
            let _ = out.write_all(b"}");
        }
    }
}

fn top_section_value(p: &DevelopParams, name: &str) -> Option<Value> {
    match name {
        "wb" => serde_json::to_value(&p.wb).ok(),
        "profile" => serde_json::to_value(&p.profile).ok(),
        "exposure" => serde_json::to_value(&p.exposure).ok(),
        "tone" => serde_json::to_value(&p.tone).ok(),
        "curve" => serde_json::to_value(&p.curve).ok(),
        "presence" => serde_json::to_value(&p.presence).ok(),
        "hsl" => serde_json::to_value(&p.hsl).ok(),
        "vibrance" => Some(Value::from(p.vibrance)),
        "saturation" => Some(Value::from(p.saturation)),
        "grading" => serde_json::to_value(&p.grading).ok(),
        "look" => serde_json::to_value(&p.look).ok(),
        "denoise" => serde_json::to_value(&p.denoise).ok(),
        "sharpen" => serde_json::to_value(&p.sharpen).ok(),
        "lens" => serde_json::to_value(&p.lens).ok(),
        "geometry" => serde_json::to_value(&p.geometry).ok(),
        "effects" => serde_json::to_value(&p.effects).ok(),
        "demosaic" => serde_json::to_value(&p.demosaic).ok(),
        "ai" => serde_json::to_value(&p.ai).ok(),
        "masks" => serde_json::to_value(&p.masks).ok(),
        "retouch" => serde_json::to_value(&p.retouch).ok(),
        "heal" => serde_json::to_value(&p.heal).ok(),
        _ => None,
    }
}

fn resolve_section_value(p: &DevelopParams, spec: &str) -> Option<Value> {
    let mut parts = spec.split('.');
    let root = parts.next()?;
    let mut cur = top_section_value(p, root)?;
    for seg in parts {
        cur = cur.get(seg)?.clone();
    }
    Some(cur)
}

fn is_ancestor_dot_path(ancestor: &str, path: &str) -> bool {
    path.strip_prefix(ancestor)
        .is_some_and(|rest| rest.starts_with('.'))
}

fn remove_dot_path(val: &mut Value, rel: &str) {
    let mut parts = rel.split('.');
    let Some(first) = parts.next() else {
        return;
    };
    let mut cur = val;
    let mut prev_seg = first;
    for next_seg in parts {
        let Some(next) = cur.as_object_mut().and_then(|m| m.get_mut(prev_seg)) else {
            return;
        };
        cur = next;
        prev_seg = next_seg;
    }
    if let Some(map) = cur.as_object_mut() {
        map.remove(prev_seg);
    }
}

/// Serializes a JSON value to canonical bytes (sorted keys, no whitespace, quantized floats).
#[must_use]
pub fn canonical_bytes(value: &Value, steps: &StepTable) -> Vec<u8> {
    canonical_bytes_at("", value, steps)
}

/// Serializes a JSON value rooted at `root_path` (e.g. `"/exposure"`) to canonical bytes.
#[must_use]
pub fn canonical_bytes_at(root_path: &str, value: &Value, steps: &StepTable) -> Vec<u8> {
    let mut out = Vec::new();
    let mut path = root_path.to_owned();
    write_canonical(&mut out, value, &mut path, steps);
    out
}

/// Computes the blake3 hash of the requested sections of `DevelopParams` in canonical form
/// (REQ-P02-05, REQ-P02-34). Supports top-level section names (`"tone"`), dot-paths
/// (`"exposure.hl_reconstruct"`), and exclusions prefixed with `'-'`
/// (`"-exposure.hl_reconstruct"`).
#[must_use]
pub fn params_hash(p: &DevelopParams, sections: &[&str]) -> [u8; 32] {
    let steps = StepTable::builtin();
    let mut includes: Vec<&str> = Vec::with_capacity(sections.len());
    let mut excludes: Vec<&str> = Vec::new();
    for &entry in sections {
        if let Some(ex) = entry.strip_prefix('-') {
            if !ex.is_empty() {
                excludes.push(ex);
            }
        } else {
            includes.push(entry);
        }
    }
    includes.sort_unstable();
    includes.dedup();
    excludes.sort_unstable();
    excludes.dedup();

    let mut hasher = blake3::Hasher::new();
    let _ = hasher.write_all(b"{");
    let mut path = String::with_capacity(48);
    let mut wrote = false;
    for sec in includes {
        if excludes
            .iter()
            .any(|&ex| ex == sec || is_ancestor_dot_path(ex, sec))
        {
            continue;
        }
        let Some(mut val) = resolve_section_value(p, sec) else {
            continue;
        };
        for &ex in &excludes {
            if let Some(rel) = ex.strip_prefix(sec).and_then(|s| s.strip_prefix('.')) {
                remove_dot_path(&mut val, rel);
            }
        }
        if wrote {
            let _ = hasher.write_all(b",");
        }
        wrote = true;
        let _ = serde_json::to_writer(&mut hasher, sec);
        let _ = hasher.write_all(b":");
        path.clear();
        for seg in sec.split('.') {
            path.push('/');
            path.push_str(seg);
        }
        write_canonical(&mut hasher, &val, &mut path, steps);
    }
    let _ = hasher.write_all(b"}");
    *hasher.finalize().as_bytes()
}

/// Convenience helper hashing every section of `DevelopParams`.
#[must_use]
pub fn params_hash_all(p: &DevelopParams) -> [u8; 32] {
    params_hash(p, &ALL_SECTIONS)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::{Map, Value, json};

    use super::super::DevelopParams;
    use super::{StepTable, canonical_bytes, canonical_bytes_at, params_hash, params_hash_all};

    // TC-UNIT-PIPE-007 (-0.0 == 0.0)
    #[test]
    fn negative_zero_hashes_identically_to_positive_zero() {
        let mut p1 = DevelopParams::default();
        let mut p2 = DevelopParams::default();
        p1.exposure.ev = 0.0;
        p2.exposure.ev = -0.0;
        assert_eq!(
            params_hash(&p1, &["exposure"]),
            params_hash(&p2, &["exposure"])
        );
        assert_eq!(params_hash_all(&p1), params_hash_all(&p2));

        let b1 = canonical_bytes(&json!({"exposure": {"ev": 0.0}}), StepTable::builtin());
        let b2 = canonical_bytes(&json!({"exposure": {"ev": -0.0}}), StepTable::builtin());
        assert_eq!(b1, b2);
        assert_eq!(b1, br#"{"exposure":{"ev":0}}"#);
    }

    // TC-UNIT-PIPE-007 (key order independence)
    #[test]
    fn key_order_does_not_change_canonical_bytes_or_hash() {
        let mut m1 = Map::new();
        m1.insert("b".into(), json!(2));
        m1.insert("a".into(), json!(1));
        let mut m2 = Map::new();
        m2.insert("a".into(), json!(1));
        m2.insert("b".into(), json!(2));
        let b1 = canonical_bytes(&Value::Object(m1), StepTable::builtin());
        let b2 = canonical_bytes(&Value::Object(m2), StepTable::builtin());
        assert_eq!(b1, b2);
        assert_eq!(b1, br#"{"a":1,"b":2}"#);

        let p = DevelopParams::default();
        assert_eq!(
            params_hash(&p, &["tone", "exposure"]),
            params_hash(&p, &["exposure", "tone"])
        );
    }

    // TC-UNIT-PIPE-007 (quantization: diff < step/1000 collapses; diff == 1 step differs)
    #[test]
    fn float_quantization_collapses_sub_quantum_and_separates_steps() {
        let steps = StepTable::builtin();
        // /exposure/ev has step = 0.01 -> quantum = 1e-5
        let mut p1 = DevelopParams::default();
        let mut p2 = DevelopParams::default();
        p1.exposure.ev = 1.0;
        p2.exposure.ev = 1.0 + 4e-6; // < 0.5 * (step / 1000)
        assert_eq!(
            params_hash(&p1, &["exposure"]),
            params_hash(&p2, &["exposure"])
        );

        p2.exposure.ev = 1.01; // +1 step
        assert_ne!(
            params_hash(&p1, &["exposure"]),
            params_hash(&p2, &["exposure"])
        );

        // /sharpen/radius has step = 0.1 -> quantum = 1e-4
        let mut s1 = DevelopParams::default();
        let mut s2 = DevelopParams::default();
        s1.sharpen.radius = 1.5;
        s2.sharpen.radius = 1.5 + 4e-5;
        assert_eq!(
            params_hash(&s1, &["sharpen"]),
            params_hash(&s2, &["sharpen"])
        );
        s2.sharpen.radius = 1.6; // +1 step
        assert_ne!(
            params_hash(&s1, &["sharpen"]),
            params_hash(&s2, &["sharpen"])
        );

        // canonical_bytes_at matches root path
        let at = canonical_bytes_at("/exposure", &json!({"ev": 1.0}), steps);
        assert_eq!(at, br#"{"ev":100000}"#);
    }

    // TC-UNIT-PIPE-007 (sub-section path hashing)
    #[test]
    fn supports_sub_section_paths() {
        let mut p1 = DevelopParams::default();
        let mut p2 = DevelopParams::default();
        p2.exposure.ev = 1.5;
        // Changing ev does not change exposure.hl_reconstruct hash
        assert_eq!(
            params_hash(&p1, &["exposure.hl_reconstruct"]),
            params_hash(&p2, &["exposure.hl_reconstruct"])
        );
        p1.exposure.hl_reconstruct = super::super::HlReconstruct::Clip;
        assert_ne!(
            params_hash(&p1, &["exposure.hl_reconstruct"]),
            params_hash(&p2, &["exposure.hl_reconstruct"])
        );
    }

    // TC-UNIT-PIPE-022 (REQ-P02-34: sub-section exclusion for N07 exposure.* \ {hl_reconstruct})
    #[test]
    fn supports_sub_section_exclusions() {
        let mut p1 = DevelopParams::default();
        let mut p2 = DevelopParams::default();
        p1.exposure.hl_reconstruct = super::super::HlReconstruct::Opposed;
        p2.exposure.hl_reconstruct = super::super::HlReconstruct::Off;

        // Excluding exposure.hl_reconstruct makes hash invariant to hl_reconstruct changes.
        assert_eq!(
            params_hash(&p1, &["exposure", "-exposure.hl_reconstruct"]),
            params_hash(&p2, &["exposure", "-exposure.hl_reconstruct"])
        );
        // Order of exclusion entries does not matter.
        assert_eq!(
            params_hash(&p1, &["exposure", "-exposure.hl_reconstruct"]),
            params_hash(&p1, &["-exposure.hl_reconstruct", "exposure"])
        );

        // Changing exposure.ev still changes the excluded hash.
        p2.exposure.ev = 0.75;
        assert_ne!(
            params_hash(&p1, &["exposure", "-exposure.hl_reconstruct"]),
            params_hash(&p2, &["exposure", "-exposure.hl_reconstruct"])
        );

        // Nested exclusion removes only the targeted leaf.
        let mut e1 = DevelopParams::default();
        let mut e2 = DevelopParams::default();
        e2.effects.vignette.feather = 90;
        assert_eq!(
            params_hash(&e1, &["effects", "-effects.vignette.feather"]),
            params_hash(&e2, &["effects", "-effects.vignette.feather"])
        );
        e1.effects.vignette.amount = -25;
        assert_ne!(
            params_hash(&e1, &["effects", "-effects.vignette.feather"]),
            params_hash(&e2, &["effects", "-effects.vignette.feather"])
        );
    }

    // TC-UNIT-PIPE-007 (property test: sub-quantum noise never changes hash; +1 step always does)
    proptest! {
        #[test]
        fn ev_quantization_property(ev_steps in -499i16..=499i16, noise_unit in -4i8..=4i8) {
            let base = f32::from(ev_steps) * 0.01;
            let noisy = base + f32::from(noise_unit) * 1e-6; // |delta| <= 4e-6 < 0.5 * (0.01 / 1000)
            let next_step = base + 0.01;

            let mut p_base = DevelopParams::default();
            let mut p_noisy = DevelopParams::default();
            let mut p_next = DevelopParams::default();
            p_base.exposure.ev = base;
            p_noisy.exposure.ev = noisy;
            p_next.exposure.ev = next_step;

            prop_assert_eq!(
                params_hash(&p_base, &["exposure"]),
                params_hash(&p_noisy, &["exposure"])
            );
            prop_assert_ne!(
                params_hash(&p_base, &["exposure"]),
                params_hash(&p_next, &["exposure"])
            );
        }
    }
}
