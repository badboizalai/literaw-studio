//! Amount engine (contracts/amount-rules.md §3): pure and deterministic. Rule, range and step of
//! every leaf come from `params_schema()`.

use crate::{PresetGroup, WbOverlay};
use literaw_core::nodes::curve::lerp::lerp_points;
use literaw_core::nodes::grading::lerp::lerp_wheel;
use literaw_core::nodes::wb::{WbResolved, lerp_temp_mired};
use literaw_core::params::{AmountRule, CurvePoints, Wheel, params_schema};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// One applied preset, kept by the session so that Amount can change later (REQ-L01-07/08).
/// The keys of `a` and `b` are JSON Pointers into `DevelopParams`.
#[derive(Debug, Clone, PartialEq)]
pub struct ApplyPlan {
    pub preset_id: String,
    /// blake3 of the canonical preset.
    pub preset_hash: [u8; 32],
    pub groups: Vec<PresetGroup>,
    /// Stored values before the preset, for at least every path of `b`.
    pub a: BTreeMap<String, Value>,
    /// Values at Amount 100. WB is absolute here, see [`resolve_wb`].
    pub b: BTreeMap<String, Value>,
    /// Effective WB of A, from `nodes::wb::resolve`. Needed when `b` has WB leaves: in mode
    /// `as_shot`/`auto` the stored `temp_k`/`tint` are not the real ones (REQ-L01-13).
    pub wb_a: Option<WbResolved>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ResolveError {
    #[error("path {0} is not in the params schema")]
    UnknownPath(String),
    #[error("missing value or wrong type at {0}")]
    Type(String),
}

/// P(t) of every path of the plan, as an RFC 7396 merge patch (REQ-L01-05/06). `t` is Amount / 100,
/// limited to `[0, 2]` and whole percents: 0 gives `a`, 1 gives `b`, both unchanged.
///
/// # Errors
/// [`ResolveError`] if a path is not a preset leaf, or a value is missing or has the wrong type.
pub fn resolve(plan: &ApplyPlan, t: f32) -> Result<Value, ResolveError> {
    #[allow(clippy::cast_possible_truncation)] // clamped first
    let percent = (t * 100.0).round().clamp(0.0, 200.0) as i32;
    let mut patch = Value::Object(serde_json::Map::new());
    for (path, b) in &plan.b {
        let leaf = leaves()
            .get(path)
            .ok_or_else(|| ResolveError::UnknownPath(path.clone()))?;
        let a = plan.a.get(path).ok_or_else(|| wrong_type(path))?;
        // Protection is never extrapolated (REQ-L01-12).
        let percent = if path == "/look/skin_protect" {
            percent.min(100)
        } else {
            percent
        };
        let value = match percent {
            0 => a.clone(),
            100 => b.clone(),
            _ => plan.interpolate(path, leaf, a, b, percent)?,
        };
        let mut slot = &mut patch;
        for key in path.split('/').skip(1) {
            slot = &mut slot[key];
        }
        *slot = value;
    }
    Ok(patch)
}

/// Strength factor of the `retouch_recipe` layers: never above the preset (REQ-L01-12).
#[must_use]
pub fn retouch_scale(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

/// The `b` leaves of a WB overlay (REQ-L01-13). `as_shot` is `nodes::wb::resolve` in mode
/// `as_shot`: starting from it, not from the current WB, keeps presets from adding up.
#[must_use]
pub fn resolve_wb(overlay: &WbOverlay, as_shot: &WbResolved) -> BTreeMap<String, Value> {
    let snap = |path: &str, v: f64| leaves().get(path).map(|leaf| leaf.value(leaf.round(v)));
    let (mode, temp_k, tint) = match overlay {
        WbOverlay::Relative { relative } => {
            // The sum can reach 0 or less: that is hotter than any allowed temperature.
            let mired = 1e6 / as_shot.temp_k + f64::from(relative.temp_mired_delta);
            let tint = as_shot.tint + f64::from(relative.tint_delta);
            (
                None,
                snap("/wb/temp_k", 1e6 / mired.max(1.0)),
                snap("/wb/tint", tint),
            )
        }
        WbOverlay::Absolute { mode, temp_k, tint } => {
            (mode.clone(), temp_k.map(Value::from), tint.map(Value::from))
        }
    };
    let custom = (temp_k.is_some() || tint.is_some()).then(|| "custom".to_owned());
    [
        ("/wb/mode", mode.or(custom).map(Value::from)),
        ("/wb/temp_k", temp_k),
        ("/wb/tint", tint),
    ]
    .into_iter()
    .filter_map(|(path, v)| Some((path.to_owned(), v?)))
    .collect()
}

fn wrong_type(path: &str) -> ResolveError {
    ResolveError::Type(path.to_owned())
}

fn parse<T: for<'de> Deserialize<'de>>(path: &str, v: &Value) -> Result<T, ResolveError> {
    T::deserialize(v).map_err(|_| wrong_type(path))
}

impl ApplyPlan {
    fn interpolate(
        &self,
        path: &str,
        leaf: &Leaf,
        a: &Value,
        b: &Value,
        percent: i32,
    ) -> Result<Value, ResolveError> {
        let lerp = || {
            let a = match (path, &self.wb_a) {
                ("/wb/tint", Some(wb)) => leaf.round(wb.tint),
                _ => parse(path, a)?,
            };
            Ok(leaf.lerp(a, parse(path, b)?, percent))
        };
        match leaf.rule {
            AmountRule::Discrete => Ok(b.clone()),
            AmountRule::Lerp => lerp(),
            AmountRule::Scale if self.same_look() => lerp(),
            AmountRule::Scale => Ok(leaf.lerp(0.0, parse(path, b)?, percent)),
            AmountRule::LerpMired => {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped
                let a = match &self.wb_a {
                    Some(wb) => wb.temp_k.round().clamp(leaf.min, leaf.max) as u16,
                    None => parse(path, a)?,
                };
                #[allow(clippy::cast_precision_loss)] // ≤ 200
                let temp = lerp_temp_mired(a, parse(path, b)?, percent as f32 / 100.0);
                Ok(leaf.value(leaf.round(f64::from(temp))))
            }
            AmountRule::LerpPoints => {
                let (a, b): (CurvePoints, CurvePoints) = (parse(path, a)?, parse(path, b)?);
                let points = lerp_points(&a, &b, f64::from(percent) / 100.0);
                Ok(points.iter().map(|p| Value::from(p.to_vec())).collect())
            }
            AmountRule::LerpPolar => {
                let zone = path.trim_end_matches(['h', 's']);
                if path.ends_with('s') && !self.b.contains_key(&format!("{zone}h")) {
                    return lerp(); // the hue is not touched, so this is a plain number
                }
                let (h, s) = self.wheel(zone, percent)?;
                Ok(leaf.value(if path.ends_with('h') {
                    h.round() % 360.0
                } else {
                    s.round()
                }))
            }
        }
    }

    /// `(h, s)` of a wheel. If the preset has only the hue, its direction does not depend on `s`.
    fn wheel(&self, zone: &str, percent: i32) -> Result<(f64, f64), ResolveError> {
        let part = |side: &BTreeMap<String, Value>, key: &str| {
            let path = format!("{zone}{key}");
            if key == "s" && !self.b.contains_key(&path) {
                return Ok(100);
            }
            let v = side.get(&path).ok_or_else(|| wrong_type(&path))?;
            parse::<i16>(&path, v)
        };
        let wheel = |side| {
            Ok(Wheel {
                h: part(side, "h")?,
                s: part(side, "s")?,
                l: 0,
            })
        };
        let (h, s, _) = lerp_wheel(&wheel(&self.a)?, &wheel(&self.b)?, percent);
        Ok((h, s))
    }

    /// `(lut_id, film_sim)` is the same in A and B; an absent path is not touched.
    fn same_look(&self) -> bool {
        ["/look/lut_id", "/look/film_sim"]
            .iter()
            .all(|p| self.b.get(*p).is_none_or(|b| self.a.get(*p) == Some(b)))
    }
}

struct Leaf {
    rule: AmountRule,
    min: f64,
    max: f64,
    step: f64,
}

impl Leaf {
    /// Rounds to `step`, half away from zero, inside `[min, max]`.
    fn round(&self, v: f64) -> f64 {
        let v = if self.step < 1.0 {
            // Dividing by a whole number gives the float closest to the decimal: 0.18, not 0.1800…01.
            let per_unit = (1.0 / self.step).round();
            (v * per_unit).round() / per_unit
        } else {
            (v / self.step).round() * self.step
        };
        v.clamp(self.min, self.max)
    }

    /// `percent * (b - a)` first: exact for integers, so ties are real ties.
    fn lerp(&self, a: f64, b: f64, percent: i32) -> Value {
        let mut v = self.round(a + f64::from(percent) * (b - a) / 100.0);
        if percent <= 100 {
            v = v.clamp(a.min(b), a.max(b)); // `a` and `b` need not be on a step
        }
        self.value(v)
    }

    /// Leaves with a whole step are integers in `DevelopParams`.
    #[allow(clippy::cast_possible_truncation)] // inside [min, max]
    fn value(&self, v: f64) -> Value {
        if self.step < 1.0 {
            Value::from(v)
        } else {
            Value::from(v as i64)
        }
    }
}

/// Every schema leaf with an Amount rule.
fn leaves() -> &'static BTreeMap<String, Leaf> {
    static LEAVES: OnceLock<BTreeMap<String, Leaf>> = OnceLock::new();
    LEAVES.get_or_init(|| {
        let schema = params_schema();
        let mut out = BTreeMap::new();
        collect(&schema, &schema, "", &mut out);
        out
    })
}

fn collect(root: &Value, node: &Value, path: &str, out: &mut BTreeMap<String, Leaf>) {
    let x = &node["x-literaw"];
    if let Ok(rule) = AmountRule::deserialize(&x["amount"]) {
        let leaf = Leaf {
            rule,
            min: node["minimum"].as_f64().unwrap_or(f64::NEG_INFINITY),
            max: node["maximum"].as_f64().unwrap_or(f64::INFINITY),
            step: x["step"].as_f64().unwrap_or(1.0),
        };
        out.insert(path.to_owned(), leaf);
        return;
    }
    let target = node["$ref"]
        .as_str()
        .and_then(|r| root.pointer(r.trim_start_matches('#')))
        .unwrap_or(node);
    for (key, child) in target["properties"].as_object().into_iter().flatten() {
        collect(root, child, &format!("{path}/{key}"), out);
    }
}
