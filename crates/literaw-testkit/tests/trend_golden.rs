//! T-L04-09 machine gate regression coverage. Synthetic frames exercise the shared renderer.
#![allow(clippy::unwrap_used)]

use std::{path::Path, sync::Arc};

use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_core::{
    graph::SourceColor,
    nodes::{color_base::ColorBaseSource, exposure::BaseEv},
    params::DevelopParams,
    pyramid::LinearImage,
};
use literaw_preset::load_preset;
use serde_json::json;

#[path = "../../../tools/trend-gate/mod.rs"]
mod trend_gate;

use trend_gate::{
    gate::{Face, GateImage, measure_candidate},
    metrics::Status,
    render::{GateError, RenderProbe, apply_amount},
    report::{inventory, read_candidates},
};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const REAL_CANDIDATE: &[u8] =
    include_bytes!("../../../content/trend/presets/int_trung_tinh_01.literaw-preset.json");
const RECIPE_CANDIDATE: &[u8] =
    include_bytes!("../../../content/trend/presets/vn_trong_lanh_01.literaw-preset.json");

const HALATION_CANDIDATE: &[u8] =
    include_bytes!("../../../content/trend/presets/vn_film_am_01.literaw-preset.json");

/// Same synthetic camera as `effects_golden.rs`.
fn camera() -> SourceColor {
    let matrix = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    SourceColor::Raw(Arc::new(ColorBaseSource {
        model: CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(matrix))
            .unwrap(),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
        base_ev: BaseEv::default(),
    }))
}

fn flat(rgb: [f32; 3]) -> LinearImage {
    LinearImage {
        w: 8,
        h: 8,
        data: vec![[rgb[0], rgb[1], rgb[2], 1.0]; 64],
    }
}

/// Linear working-space skin tone.
const SKIN: [f32; 3] = [0.24, 0.18, 0.125];

/// 40 portraits, 10 per Monk group, then 10 images without people.
fn full_set() -> Vec<GateImage> {
    (0..50)
        .map(|i| GateImage {
            source: flat(if i < 40 { SKIN } else { [0.1, 0.2, 0.3] }),
            color: SourceColor::WorkingRgb,
            faces: (i < 40)
                .then(|| Face {
                    monk_group: i % 4,
                    skin: vec![true; 64],
                })
                .into_iter()
                .collect(),
        })
        .collect()
}

// TC-GOLD-TRD-001
#[test]
fn candidate_is_measured_at_both_amounts_per_monk_group() {
    let mut preset = load_preset(REAL_CANDIDATE).unwrap().file;
    let got = measure_candidate(&preset, full_set()).unwrap();
    for (result, amount) in got.iter().zip([preset.amount_default, 150]) {
        assert_eq!(result.amount, amount);
        assert_eq!(result.groups, [(10, 10); 4], "{result:?}");
        assert_eq!(result.status, Status::Pass);
    }

    // One portrait below the minimum, or one face without skin pixels: no verdict.
    let mut no_skin = full_set();
    no_skin[0].faces[0].skin.fill(false);
    for set in [full_set().split_off(1), no_skin] {
        let got = measure_candidate(&preset, set).unwrap();
        assert!(got.iter().all(|r| r.status == Status::Pending), "{got:?}");
    }

    // The corporate ΔL* limit must stop a strong exposure push.
    preset.params["exposure"] = json!({"ev": 1.0});
    let got = measure_candidate(&preset, full_set()).unwrap();
    assert!(got.iter().all(|r| r.status == Status::Fail), "{got:?}");
}

// TC-GOLD-TRD-001
#[test]
fn a_raw_source_goes_through_the_camera_steps() {
    let preset = load_preset(REAL_CANDIDATE).unwrap().file;
    let baseline = DevelopParams::default();
    let image = flat([0.2, 0.2, 0.15]);
    let params = apply_amount(&preset, &baseline, 150, false).unwrap();
    let mut raw = RenderProbe::new(&image, camera()).unwrap();
    let mut rgb = RenderProbe::new(&image, SourceColor::WorkingRgb).unwrap();
    let developed = raw.render(&params).unwrap();
    assert_ne!(developed, raw.render(&baseline).unwrap());
    assert_ne!(developed, rgb.render(&params).unwrap());
}

// TC-GOLD-TRD-001
#[test]
fn steps_the_renderer_skips_are_errors_not_passes() {
    let baseline = DevelopParams::default();
    let recipe = load_preset(RECIPE_CANDIDATE).unwrap().file;
    assert!(apply_amount(&recipe, &baseline, 150, false).is_ok());
    assert!(matches!(
        measure_candidate(&recipe, full_set()),
        Err(GateError::RecipeUnavailable)
    ));
    let halation = load_preset(HALATION_CANDIDATE).unwrap().file;
    assert!(matches!(
        measure_candidate(&halation, full_set()),
        Err(GateError::LightEffectsUnavailable)
    ));

    let mut saved = baseline;
    saved.retouch.layers.push(json!({
        "id":"tone",
        "type":"skin_tone",
        "enabled":true,
        "opacity":100,
        "params":{"preset":"cream","amount":70}
    }));
    assert!(matches!(
        RenderProbe::new(&flat(SKIN), SourceColor::WorkingRgb)
            .unwrap()
            .render(&saved),
        Err(GateError::RetouchUnavailable)
    ));
}
// TC-GOLD-TRD-001
#[test]
fn public_checkout_inventory_is_pending_and_fingerprinted() {
    let root = Path::new(ROOT);
    let candidates = read_candidates(&root.join("content/trend/presets")).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../../testdata/trend/trd_set.json")).unwrap();
    let got = inventory(&candidates, &manifest);
    assert_eq!(candidates.len(), 40);
    assert_eq!(got["candidates"]["vn_trong_lanh_01"]["machine"], "pending");
    assert_eq!(
        got["candidates"]["vn_trong_lanh_01"]["blocked_by"],
        GateError::RecipeUnavailable.to_string()
    );
    assert_eq!(
        got["candidates"]["vn_trong_lanh_01"]["amounts"],
        json!([80, 150])
    );
    assert_eq!(
        got["candidates"]["int_trung_tinh_01"]["fingerprint"],
        blake3::hash(REAL_CANDIDATE).to_hex().to_string()
    );
    if let Some(path) = std::env::var_os("LITERAW_TREND_INVENTORY_OUT") {
        let mut serialized = serde_json::to_string_pretty(&got).unwrap();
        serialized.push('\n');
        std::fs::write(path, serialized).unwrap();
    } else {
        let checked_in: serde_json::Value =
            serde_json::from_str(include_str!("../../../testdata/trend/gate_report.json")).unwrap();
        assert_eq!(got, checked_in);
    }
}
