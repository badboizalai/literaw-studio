//! SPEC-L04 TC-GOLD-CTX-001: pixels of the context tone, and no pixel change from selecting a
//! context or from new catalog data. Params go through the Develop executor.
//!
//! `ctx_apply` itself is tested in `literaw-app/tests/context_apply.rs`; this crate cannot depend
//! on the app, so `toned` restates the rule of plan §2.2 from the same bundled profiles.
//! The baselines await Imaging + Trend Curator review; never regenerate them to get green.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::unwrap_used
)]

use std::sync::Arc;

use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, MemoryNodeCache, PreviewRequest,
    Quality, RenderCtx, SourceColor,
};
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::demosaic::CfaKind;
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::nodes::wb;
use literaw_core::params::{ChangeSource, DevelopParams, ParamStore, SourceKind, Wb};
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use literaw_io::context::{BUNDLED_PROFILES_JSON, ContextCatalog, WARMTH_TO_MIRED};
use literaw_io::sidecar::SidecarDoc;
use literaw_preset::{WbOverlay, WbRelative, resolve_wb};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const WB: [f32; 3] = [1.9, 1.0, 1.6];
/// Side of a patch in the frame. Previews keep no L0, so the frame is L2 of a 4x source.
const PATCH: u32 = 16;
const LEVEL: u8 = 2;
/// Scene-linear patches: two skin tones, grey, red, green, blue.
const PATCHES: [[f32; 3]; 6] = [
    [0.42, 0.28, 0.21],
    [0.16, 0.09, 0.06],
    [0.18, 0.18, 0.18],
    [0.35, 0.06, 0.05],
    [0.08, 0.26, 0.07],
    [0.05, 0.10, 0.36],
];

fn color() -> ColorBaseSource {
    let matrix = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    ColorBaseSource {
        model: CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(matrix))
            .unwrap(),
        wb_as_shot: Some(WB),
        base_ev: BaseEv::default(),
    }
}

/// sRGB 8-bit pixels of `params` over the patches, without the cache of another render.
fn render(params: &DevelopParams) -> Vec<u8> {
    let side = PATCH << LEVEL;
    let (w, h) = (side * PATCHES.len() as u32, side);
    let data = (0..w * h)
        .map(|i| {
            let rgb = PATCHES[(i % w / side) as usize];
            [rgb[0] / WB[0], rgb[1] / WB[1], rgb[2] / WB[2], 0.0]
        })
        .collect();
    let mut pyramid = PreviewPyramid::new(w, h);
    pyramid.build_from(0, &LinearImage { w, h, data }).unwrap();
    let executor = DevelopExecutor::new(
        DevelopConfig {
            color: SourceColor::Raw(Arc::new(color())),
            long_edge_l0: w,
            noise_model: None,
            cfa: Some(CfaKind::Bayer),
            lut_loader: None,
        },
        Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 16 << 20,
        })),
    )
    .unwrap();
    let source = SourceFrame {
        size: (w >> LEVEL, h >> LEVEL),
        exif: 1,
        focal_35mm: None,
    };
    let map = GeomMap::of_image(&params.geometry, &source, None);
    let request = PreviewRequest {
        params,
        map: &map,
        ctx: &RenderCtx {
            source_fast_hash: "b3:g-ctx".into(),
            decoder_version: "synthetic".into(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter: AdapterClass::Cpu,
        },
        session: "g-ctx",
        level: LEVEL,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel: &CancellationToken::new(),
    };
    executor.render_preview(&pyramid, &request).unwrap().rgba8
}

/// Mean RGB of the inner 8×8 pixels of each patch.
fn means(rgba: &[u8]) -> Vec<[f64; 3]> {
    let w = (PATCH * PATCHES.len() as u32) as usize;
    (0..PATCHES.len())
        .map(|n| {
            std::array::from_fn(|c| {
                let sum: u32 = (4..12)
                    .flat_map(|y| (4..12).map(move |x| (y, x)))
                    .map(|(y, x)| u32::from(rgba[4 * (y * w + n * PATCH as usize + x) + c]))
                    .sum();
                f64::from(sum) / 64.0
            })
        })
        .collect()
}

fn base() -> ParamStore {
    let mut store = ParamStore::new(
        DevelopParams::defaults_for(SourceKind::Raw),
        SourceKind::Raw,
    );
    // No noise model for synthetic pixels, no sharpening halo at the patch edges.
    let patch = json!({
        "denoise": {"chroma": 0}, "sharpen": {"amount": 0},
        "tone": {"contrast": 10}, "saturation": 4
    });
    store
        .apply_merge_patch(&patch, None, None, ChangeSource::Ui)
        .unwrap();
    store
}

fn toned(catalog: &ContextCatalog, id: &str) -> DevelopParams {
    let tone = catalog.get(id).unwrap().tone_defaults;
    let mut store = base();
    let (contrast, saturation) = (store.get().tone.contrast, store.get().saturation);
    let mut patch = json!({
        "tone": {"contrast": contrast + tone.contrast_delta},
        "saturation": saturation + tone.saturation_delta,
    });
    if tone.warmth_delta != 0.0 {
        let color = color();
        let as_shot = wb::resolve(&Wb::default(), color.wb_as_shot, &color.model, None);
        let relative = WbRelative {
            temp_mired_delta: WARMTH_TO_MIRED * tone.warmth_delta,
            tint_delta: 0,
        };
        for (path, value) in resolve_wb(&WbOverlay::Relative { relative }, &as_shot) {
            patch["wb"][path.trim_start_matches("/wb/")] = value;
        }
    }
    store
        .apply_merge_patch(&patch, None, None, ChangeSource::Auto)
        .unwrap();
    store.get().clone()
}

// TC-GOLD-CTX-001
#[test]
fn context_tone_matches_the_golden_patches() {
    let catalog = ContextCatalog::load_bundled().unwrap().catalog;
    let golden: [(&str, [[f64; 3]; 6]); 4] = [
        (
            "graduation",
            [
                [198.5, 144.9, 113.2],
                [134.3, 70.5, 40.8],
                [117.3, 117.3, 117.3],
                [202.4, 0.0, 60.4],
                [0.0, 152.5, 69.9],
                [36.9, 25.8, 193.9],
            ],
        ),
        (
            "wedding",
            [
                [196.6, 146.3, 116.3],
                [132.0, 72.4, 44.5],
                [118.0, 117.5, 116.5],
                [203.1, 0.0, 60.7],
                [0.0, 152.8, 69.5],
                [37.1, 34.4, 186.1],
            ],
        ),
        (
            "food",
            [
                [202.8, 144.6, 107.3],
                [137.7, 68.5, 34.2],
                [119.5, 117.6, 114.8],
                [203.2, 0.0, 58.8],
                [0.0, 153.3, 70.2],
                [37.3, 13.9, 196.4],
            ],
        ),
        (
            "night_neon",
            [
                [202.6, 147.0, 113.4],
                [133.4, 67.5, 36.7],
                [117.2, 117.2, 117.2],
                [200.6, 0.0, 59.2],
                [0.0, 153.8, 70.8],
                [33.2, 16.3, 192.9],
            ],
        ),
    ];
    let mut wrong = Vec::new();
    for (id, expected) in golden {
        let actual = means(&render(&toned(&catalog, id)));
        // One 8-bit code: dither and the last float bits of another CPU.
        let close = actual
            .iter()
            .flatten()
            .zip(expected.iter().flatten())
            .all(|(a, e)| (a - e).abs() <= 1.0);
        if !close {
            wrong.push((id, actual));
        }
    }
    assert!(wrong.is_empty(), "{wrong:.1?}");
}

// TC-GOLD-CTX-001: positive warmth must warm the picture (the −6 mired factor of spec §9 Q4).
#[test]
fn positive_warmth_moves_grey_to_warm() {
    let catalog = ContextCatalog::load_bundled().unwrap().catalog;
    let warm = toned(&catalog, "food");
    let mut neutral = warm.clone();
    neutral.wb = Wb::default();
    let red_over_blue = |p: &DevelopParams| {
        let grey = means(&render(p))[2];
        grey[0] - grey[2]
    };
    assert!(red_over_blue(&warm) > red_over_blue(&neutral) + 1.0);
}

// TC-GOLD-CTX-001: REQ-L04-04, REQ-L04-23.
#[test]
fn selecting_and_new_catalog_data_keep_every_pixel() {
    let mut data: Value = serde_json::from_str(BUNDLED_PROFILES_JSON).unwrap();
    let old = ContextCatalog::load_str(&data.to_string()).unwrap().catalog;
    let applied = toned(&old, "wedding");
    let before = render(&applied);
    assert_ne!(before, render(base().get()), "the fixture shows the tone");

    // Save with the old data, select another context, open with the new data.
    let sidecar = include_str!("../../literaw-io/tests/fixtures/sidecars/v3/minimal.literaw.json");
    let mut doc = SidecarDoc::from_value(serde_json::from_str(sidecar).unwrap()).unwrap();
    doc.params = applied;
    doc.meta.context_id = Some("graduation".into());
    let saved = doc.to_value().unwrap();

    data["data_version"] = json!("2099.1");
    for profile in data["profiles"].as_array_mut().unwrap() {
        profile["tone_defaults"] =
            json!({"contrast_delta": 20, "saturation_delta": -20, "warmth_delta": 2.0});
    }
    let new = ContextCatalog::load_str(&data.to_string()).unwrap().catalog;
    assert_ne!(toned(&new, "wedding"), toned(&old, "wedding"));

    let reopened = SidecarDoc::from_value(saved).unwrap();
    assert_eq!(reopened.meta.context_id.as_deref(), Some("graduation"));
    assert!(before == render(&reopened.params), "pixels changed");
}
