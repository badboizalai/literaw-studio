//! Research JSON -> L01 `PresetFile` converter (`SPEC-L01/contracts/amount-rules.md` §5,
//! `SPEC-L04/contracts/trend-pack-manifest.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use literaw_core::params::PARAMS_SCHEMA_VERSION;
use literaw_preset::{
    PRESET_SCHEMA_URL, PRESET_SCHEMA_VERSION, PresetAssets, PresetFile, PresetGroup, PresetName,
    Provenance, rule_of,
};
use serde_json::{Map, Value, json};

use crate::PackBuildError;
use crate::catalog::{CANDIDATES, CandidateOrigin, CandidateSpec, curator_params};

const WB_RESEARCH_TO_MIRED: f64 = -3.0;
const INTERNAL_COLLECTED_DATE: &str = "2027-01-02";

/// Builds all 40 `PresetFile` candidates deterministically from `docs/06-research/` and
/// Curator internal specs.
///
/// # Errors
/// Returns [`PackBuildError`] if research files are missing, malformed, or lack an expected id.
pub fn build_all_candidates(repo_root: &Path) -> Result<Vec<PresetFile>, PackBuildError> {
    let vn = load_research_map(&repo_root.join("docs/06-research/presets_vn.json"))?;
    let cn = load_research_map(&repo_root.join("docs/06-research/presets_cn.json"))?;

    let mut out = Vec::with_capacity(CANDIDATES.len());
    for spec in &CANDIDATES {
        let preset = match spec.origin {
            CandidateOrigin::ResearchVn(raw_id) => {
                let raw = vn.get(raw_id).ok_or_else(|| {
                    PackBuildError::Validation(format!("missing {raw_id} in presets_vn.json"))
                })?;
                convert_research_entry(spec, raw_id, raw)
            }
            CandidateOrigin::ResearchCn(raw_id) => {
                let raw = cn.get(raw_id).ok_or_else(|| {
                    PackBuildError::Validation(format!("missing {raw_id} in presets_cn.json"))
                })?;
                convert_research_entry(spec, raw_id, raw)
            }
            CandidateOrigin::ResearchCnTable(table_ref) => {
                build_curator_entry(spec, Some(table_ref), "2026-12-16")?
            }
            CandidateOrigin::Internal => build_curator_entry(spec, None, INTERNAL_COLLECTED_DATE)?,
        };
        out.push(preset);
    }
    Ok(out)
}

fn load_research_map(path: &Path) -> Result<BTreeMap<String, Value>, PackBuildError> {
    let text = fs::read_to_string(path)?;
    let arr: Vec<Value> = serde_json::from_str(&text)?;
    let mut map = BTreeMap::new();
    for item in arr {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                PackBuildError::Validation(format!("entry without id in {}", path.display()))
            })?
            .to_owned();
        map.insert(id, item);
    }
    Ok(map)
}

fn build_curator_entry(
    spec: &CandidateSpec,
    derived_from: Option<&str>,
    collected: &str,
) -> Result<PresetFile, PackBuildError> {
    let (params, unsourced_fields) = curator_params(spec.id).ok_or_else(|| {
        PackBuildError::Validation(format!("missing curator params for {}", spec.id))
    })?;
    let retouch_recipe = spec
        .retouch_recipe
        .map(crate::catalog::SkinToneRecipeSpec::into_recipe);
    let groups = infer_groups(&params, retouch_recipe.is_some());

    Ok(PresetFile {
        schema_url: Some(PRESET_SCHEMA_URL.to_owned()),
        schema_version: PRESET_SCHEMA_VERSION,
        id: spec.id.to_owned(),
        version: "1.0.0".to_owned(),
        name: PresetName::Text {
            vi: spec.name_vi.to_owned(),
            en: Some(spec.name_en.to_owned()),
        },
        description: Some(PresetName::Text {
            vi: spec.desc_vi.to_owned(),
            en: Some(spec.desc_en.to_owned()),
        }),
        category: spec.category,
        tags: spec.tags.iter().map(|s| (*s).to_owned()).collect(),
        context: spec.context.iter().map(|s| (*s).to_owned()).collect(),
        avoid_context: spec.avoid_context.iter().map(|s| (*s).to_owned()).collect(),
        provenance: Provenance {
            source: spec.provenance_source(),
            urls: Vec::new(),
            collected: Some(collected.to_owned()),
            derived_from: derived_from.map(ToOwned::to_owned),
            verified_from_source: false,
            unsourced_fields,
            dropped_fields: Vec::new(),
            confidence: Some(spec.confidence.to_owned()),
            curator: Some("trend_curator".to_owned()),
            bap_report: None,
            experimental: true,
        },
        amount_default: spec.amount_default,
        groups,
        params_schema_version: PARAMS_SCHEMA_VERSION,
        params,
        skin_protect: Some(spec.skin_protect),
        retouch_recipe,
        assets: PresetAssets::default(),
        thumbnail: None,
        extra: BTreeMap::new(),
    })
}

fn convert_research_entry(spec: &CandidateSpec, raw_id: &str, raw: &Value) -> PresetFile {
    let mut params = Map::new();
    let mut dropped_fields = Vec::new();

    convert_wb(raw, &mut params);
    convert_tone_and_exposure(raw, &mut params);
    convert_presence_and_saturation(raw, &mut params);
    convert_curve(raw, &mut params);
    convert_hsl(raw, &mut params);
    convert_grading(raw, &mut params);
    convert_effects(raw, &mut params, &mut dropped_fields);

    let params_val = Value::Object(params);
    let retouch_recipe = spec
        .retouch_recipe
        .map(crate::catalog::SkinToneRecipeSpec::into_recipe);
    let groups = infer_groups(&params_val, retouch_recipe.is_some());

    let urls = extract_valid_urls(raw);
    let collected = raw
        .pointer("/source/collected")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let verified_from_source = raw
        .get("verified_from_source")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let unsourced_fields = raw
        .get("unsourced_fields")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    // Research skin_protect is 0..1; convert to 0..100 and raise to catalog minimum.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let raw_sp = raw
        .get("skin_protect")
        .and_then(Value::as_f64)
        .map_or(0_u8, |v| (v * 100.0).round().clamp(0.0, 100.0) as u8);
    let skin_protect = raw_sp.max(spec.skin_protect);

    PresetFile {
        schema_url: Some(PRESET_SCHEMA_URL.to_owned()),
        schema_version: PRESET_SCHEMA_VERSION,
        id: spec.id.to_owned(),
        version: "1.0.0".to_owned(),
        name: PresetName::Text {
            vi: spec.name_vi.to_owned(),
            en: Some(spec.name_en.to_owned()),
        },
        description: Some(PresetName::Text {
            vi: spec.desc_vi.to_owned(),
            en: Some(spec.desc_en.to_owned()),
        }),
        category: spec.category,
        tags: spec.tags.iter().map(|s| (*s).to_owned()).collect(),
        context: spec.context.iter().map(|s| (*s).to_owned()).collect(),
        avoid_context: spec.avoid_context.iter().map(|s| (*s).to_owned()).collect(),
        provenance: Provenance {
            source: spec.provenance_source(),
            urls,
            collected,
            derived_from: Some(raw_id.to_owned()),
            verified_from_source,
            unsourced_fields,
            dropped_fields,
            confidence: Some(spec.confidence.to_owned()),
            curator: Some("trend_curator".to_owned()),
            bap_report: None,
            experimental: true,
        },
        amount_default: spec.amount_default,
        groups,
        params_schema_version: PARAMS_SCHEMA_VERSION,
        params: params_val,
        skin_protect: Some(skin_protect),
        retouch_recipe,
        assets: PresetAssets::default(),
        thumbnail: None,
        extra: BTreeMap::new(),
    }
}

fn extract_valid_urls(raw: &Value) -> Vec<String> {
    let Some(url) = raw.pointer("/source/url").and_then(Value::as_str) else {
        return Vec::new();
    };
    if url.starts_with("https://") || url.starts_with("http://") {
        vec![url.to_owned()]
    } else {
        Vec::new()
    }
}

fn convert_wb(raw: &Value, params: &mut Map<String, Value>) {
    let Some(wb) = raw.get("wb").and_then(Value::as_object) else {
        return;
    };
    let temp = wb.get("temp").and_then(Value::as_f64).unwrap_or(0.0);
    let tint = wb.get("tint").and_then(Value::as_i64).unwrap_or(0);
    if temp == 0.0 && tint == 0 {
        return;
    }
    let mired = (WB_RESEARCH_TO_MIRED * temp).clamp(-200.0, 200.0);
    let tint_delta = tint.clamp(-150, 150);
    params.insert(
        "wb".to_owned(),
        json!({
            "relative": {
                "temp_mired_delta": mired,
                "tint_delta": tint_delta
            }
        }),
    );
}

fn convert_tone_and_exposure(raw: &Value, params: &mut Map<String, Value>) {
    let Some(tone) = raw.get("tone").and_then(Value::as_object) else {
        return;
    };
    if let Some(ev) = tone.get("exposure").and_then(Value::as_f64) {
        params.insert("exposure".to_owned(), json!({ "ev": ev }));
    }
    let mut tone_out = Map::new();
    for key in ["contrast", "highlights", "shadows", "whites", "blacks"] {
        if let Some(v) = tone.get(key) {
            tone_out.insert(key.to_owned(), v.clone());
        }
    }
    if !tone_out.is_empty() {
        params.insert("tone".to_owned(), Value::Object(tone_out));
    }
}

fn convert_presence_and_saturation(raw: &Value, params: &mut Map<String, Value>) {
    if let Some(pres) = raw.get("presence").and_then(Value::as_object) {
        for key in ["vibrance", "saturation"] {
            if let Some(v) = pres.get(key) {
                params.insert(key.to_owned(), v.clone());
            }
        }
    }
}

fn convert_curve(raw: &Value, params: &mut Map<String, Value>) {
    let Some(pts) = raw.pointer("/curve/rgb").and_then(Value::as_array) else {
        return;
    };
    let mut norm = Vec::with_capacity(pts.len());
    for pt in pts {
        if let Some(pair) = pt.as_array()
            && pair.len() == 2
            && let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64())
        {
            let nx = ((x / 255.0) * 10_000.0).round() / 10_000.0;
            let ny = ((y / 255.0) * 10_000.0).round() / 10_000.0;
            norm.push(json!([nx.clamp(0.0, 1.0), ny.clamp(0.0, 1.0)]));
        }
    }
    if norm.len() >= 2 {
        params.insert("curve".to_owned(), json!({ "rgb": norm }));
    }
}

fn convert_hsl(raw: &Value, params: &mut Map<String, Value>) {
    let Some(hsl) = raw.get("hsl").and_then(Value::as_object) else {
        return;
    };
    if !hsl.is_empty() {
        params.insert("hsl".to_owned(), Value::Object(hsl.clone()));
    }
}

fn convert_grading(raw: &Value, params: &mut Map<String, Value>) {
    let Some(grading) = raw.get("grading").and_then(Value::as_object) else {
        return;
    };
    let mut out = Map::new();
    for (k, v) in grading {
        let target_key = if k == "midtones" { "mids" } else { k.as_str() };
        out.insert(target_key.to_owned(), v.clone());
    }
    if !out.is_empty() {
        params.insert("grading".to_owned(), Value::Object(out));
    }
}

fn convert_effects(raw: &Value, params: &mut Map<String, Value>, dropped: &mut Vec<String>) {
    let Some(effects) = raw.get("effects").and_then(Value::as_object) else {
        return;
    };
    let mut presence = Map::new();
    let mut grain = Map::new();
    let mut vignette = Map::new();
    let mut halation = Map::new();

    for (key, val) in effects {
        match key.as_str() {
            "clarity" | "texture" => {
                presence.insert(key.clone(), val.clone());
            }
            "grain" => {
                if val.as_i64().unwrap_or(0) > 0 {
                    grain.insert("amount".to_owned(), val.clone());
                }
            }
            "grain_size" => {
                grain.insert("size".to_owned(), val.clone());
            }
            "grain_roughness" => {
                grain.insert("roughness".to_owned(), val.clone());
            }
            "vignette" => {
                vignette.insert("amount".to_owned(), val.clone());
            }
            "vignette_midpoint" => {
                vignette.insert("midpoint".to_owned(), val.clone());
            }
            "vignette_roundness" => {
                vignette.insert("roundness".to_owned(), val.clone());
            }
            "halation" => {
                if let Some(f) = val.as_f64() {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let scaled = if f <= 1.0 {
                        (f * 100.0).round().clamp(0.0, 100.0) as u64
                    } else {
                        f.round().clamp(0.0, 100.0) as u64
                    };
                    if scaled > 0 {
                        halation.insert("amount".to_owned(), Value::from(scaled));
                    }
                }
            }
            "chromatic_aberration" | "date_stamp" => {
                dropped.push(format!("effects.{key}"));
            }
            other => {
                dropped.push(format!("effects.{other}"));
            }
        }
    }

    if !presence.is_empty() {
        params.insert("presence".to_owned(), Value::Object(presence));
    }
    let mut fx = Map::new();
    if !grain.is_empty() {
        fx.insert("grain".to_owned(), Value::Object(grain));
    }
    if !vignette.is_empty() {
        fx.insert("vignette".to_owned(), Value::Object(vignette));
    }
    if !halation.is_empty() {
        fx.insert("halation".to_owned(), Value::Object(halation));
    }
    if !fx.is_empty() {
        params.insert("effects".to_owned(), Value::Object(fx));
    }
}

fn infer_groups(params: &Value, has_retouch: bool) -> Vec<PresetGroup> {
    let mut groups = BTreeSet::new();
    if let Some(obj) = params.as_object() {
        collect_groups(obj, "", &mut groups);
    }
    if has_retouch {
        groups.insert(PresetGroup::Retouch);
    }
    groups.into_iter().collect()
}

fn collect_groups(map: &Map<String, Value>, prefix: &str, groups: &mut BTreeSet<PresetGroup>) {
    for (k, v) in map {
        let path = format!("{prefix}/{k}");
        if path == "/wb" {
            groups.insert(PresetGroup::Wb);
            continue;
        }
        if let Some(child) = v.as_object() {
            collect_groups(child, &path, groups);
        } else if let Some((_, Some(g))) = rule_of(&path) {
            groups.insert(g);
        }
    }
}
