//! `dev_param_catalog` (SPEC-P02 REQ-P02-21): slider catalog read from the `x-literaw`
//! annotations of [`params_schema`].

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

use super::{AmountRule, DevelopParams, SourceKind, params_schema};

const MAX_DEPTH: usize = 16;

/// One slider leaf of the catalog (`ParamMeta`). `default` depends on the source kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ParamMeta {
    /// JSON Pointer, e.g. `/exposure/ev`.
    pub path: String,
    pub node: String,
    #[specta(type = specta_typescript::Unknown)]
    pub default: Value,
    #[specta(type = specta_typescript::Unknown)]
    pub neutral: Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub unit: Option<String>,
    pub i18n: Option<String>,
    pub tier: String,
    pub amount: AmountRule,
}

/// Every slider leaf (a schema node with `x-literaw.neutral`) for `kind`, in schema order.
#[must_use]
pub fn param_catalog(kind: SourceKind) -> Vec<ParamMeta> {
    let schema = params_schema();
    // Sparse JSON drops default-valued fields, so the schema `default` is the fallback.
    let defaults = serde_json::to_value(DevelopParams::defaults_for(kind)).unwrap_or(Value::Null);
    let mut out = Vec::new();
    collect(&schema, &schema, "", &defaults, &mut out, 0);
    out
}

fn collect(
    root: &Value,
    node: &Value,
    path: &str,
    defaults: &Value,
    out: &mut Vec<ParamMeta>,
    depth: usize,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let target = resolve_ref(root, node);
    let x = node
        .get("x-literaw")
        .or_else(|| target.get("x-literaw"))
        .filter(|x| x.get("neutral").is_some());
    if let Some(x) = x {
        if let Some(meta) = leaf(node, target, x, path, defaults) {
            out.push(meta);
        }
        return;
    }
    if let Some(props) = target.get("properties").and_then(Value::as_object) {
        for (key, child) in props {
            collect(
                root,
                child,
                &format!("{path}/{key}"),
                defaults,
                out,
                depth + 1,
            );
        }
    }
}

fn leaf(
    node: &Value,
    target: &Value,
    x: &Value,
    path: &str,
    defaults: &Value,
) -> Option<ParamMeta> {
    let num = |k: &str| {
        node.get(k)
            .or_else(|| target.get(k))
            .and_then(Value::as_f64)
    };
    Some(ParamMeta {
        path: path.to_owned(),
        node: x.get("node")?.as_str()?.to_owned(),
        default: defaults
            .pointer(path)
            .or_else(|| node.get("default"))
            .cloned()
            .unwrap_or(Value::Null),
        neutral: x.get("neutral")?.clone(),
        min: num("minimum"),
        max: num("maximum"),
        step: x.get("step").and_then(Value::as_f64),
        unit: x
            .get("unit")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        i18n: x.get("i18n").and_then(Value::as_str).map(str::to_owned),
        tier: x.get("tier")?.as_str()?.to_owned(),
        amount: serde_json::from_value(x.get("amount")?.clone()).ok()?,
    })
}

fn resolve_ref<'a>(root: &'a Value, node: &'a Value) -> &'a Value {
    node.get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix('#'))
        .and_then(|ptr| root.pointer(ptr))
        .unwrap_or(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-PARAM-006 (AC-P02-17): slider `edit.basic.exposure` carries range, step, unit, i18n.
    #[test]
    fn exposure_slider_matches_ac_p02_17() {
        let catalog = param_catalog(SourceKind::Raw);
        let ev = catalog
            .iter()
            .find(|m| m.path == "/exposure/ev")
            .expect("exposure.ev");
        assert_eq!(ev.min, Some(-5.0));
        assert_eq!(ev.max, Some(5.0));
        assert_eq!(ev.step, Some(0.01));
        assert_eq!(ev.unit.as_deref(), Some("EV"));
        assert_eq!(ev.i18n.as_deref(), Some("edit.basic.exposure"));
        assert_eq!(ev.default, serde_json::json!(0.0));
    }

    // TC-UNIT-PARAM-006: every leaf has a path, node, tier and amount; RGB defaults differ from RAW.
    #[test]
    fn catalog_is_complete_and_source_aware() {
        let raw = param_catalog(SourceKind::Raw);
        let rgb = param_catalog(SourceKind::Rgb);
        assert!(raw.len() > 50, "catalog too small: {}", raw.len());
        assert!(
            raw.iter()
                .all(|m| m.path.starts_with('/') && !m.node.is_empty())
        );
        let sharpen = |c: &[ParamMeta]| {
            c.iter()
                .find(|m| m.path == "/sharpen/amount")
                .map(|m| m.default.clone())
        };
        assert_eq!(sharpen(&raw), Some(serde_json::json!(40)));
        assert_eq!(sharpen(&rgb), Some(serde_json::json!(0)));
    }

    // TC-UNIT-TONE-010 (CHG-0076): the catalog offers no `guided`/`llf` choice, and sidecars
    // that saved one still decode.
    #[test]
    fn tone_method_offers_no_flagged_choice_but_decodes_old_values() {
        let catalog = param_catalog(SourceKind::Raw);
        let leaf = catalog
            .iter()
            .find(|m| m.path == "/tone/method")
            .expect("tone.method");
        let json = serde_json::to_string(leaf).expect("serialize");
        assert!(!json.contains("guided") && !json.contains("llf"), "{json}");
        for old in ["guided", "llf"] {
            serde_json::from_value::<crate::params::ToneMethod>(serde_json::json!(old))
                .expect("old value decodes");
        }
    }
}
