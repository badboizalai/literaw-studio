//! SPEC-L01: run resolved presets through the CPU color chain on deterministic charts.
//! Baselines in `testdata/golden/preset/manifest.json` are pending Imaging + Trend Curator review;
//! never regenerate them to force a failing test green.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::sync::Arc;

use literaw_color::cat::bradford_xy;
use literaw_color::measure::{Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_color::primaries::{D50_XY, D65_XY, REC2020, mat_inv, mat_mul, mat_vec};
use literaw_color::skin::protect_weight;
use literaw_core::graph::cache::{CacheEntry, CachePayload, Roi};
use literaw_core::graph::exec_cpu::{NodeExec, NodeInput};
use literaw_core::graph::registry::NodeId;
use literaw_core::nodes::curve::node::CurveNode;
use literaw_core::nodes::demosaic::Quality;
use literaw_core::nodes::exposure::{BaseEv, ExposureResolved};
use literaw_core::nodes::grading::{GradingResolved, masks::GRADING_CONSTS};
use literaw_core::nodes::hsl::{HslResolved, bands::BandCenters, hsl_apply};
use literaw_core::nodes::look::{LookResolved, encode::InputSpace};
use literaw_core::nodes::tone::node::ToneNode;
use literaw_core::params::{ChangeSource, DevelopParams, ParamStore, SkinProtectScope, SourceKind};
use literaw_preset::{ApplyPlan, PresetGroup, apply_skin_protect, load_preset, resolve};
use literaw_testkit::skin_shift::skin_shift_lab;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const SIZE: usize = 12;
const MANIFEST: &str = include_str!("../../../testdata/golden/preset/manifest.json");

// TC-GOLD-PRESET-001
#[test]
fn preset_amount_golden_matrix() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let mt = Mt0::new().unwrap();
    for recipe in manifest["presets"].as_array().unwrap() {
        let id = recipe["id"].as_str().unwrap();
        for amount in [50, 100, 150] {
            let params = apply(
                recipe,
                &[PresetGroup::Tone, PresetGroup::Color, PresetGroup::Look],
                amount,
            );
            for (chart, skin) in [("g3", true), ("g7", false)] {
                let label = format!("{id}/{chart}/{amount}");
                let input = chart_pixels(skin);
                let actual = render(&params, &input, recipe["lut"].as_str().unwrap())
                    .into_iter()
                    .map(|p| mt.mt1(p))
                    .collect::<Vec<_>>();
                let expected: Vec<[f64; 3]> =
                    serde_json::from_value(manifest["baselines"][&label].clone())
                        .unwrap_or_else(|err| panic!("missing or invalid baseline {label}: {err}"));
                assert_eq!(actual.len(), expected.len(), "{label}");
                assert!(actual.iter().flatten().all(|v| v.is_finite()), "{label}");
                let stats = image_stats(&actual, &expected, None);
                let similarity = ssim(&actual, &expected);
                eprintln!(
                    "{label}: ΔE00 mean {:.6}, p95 {:.6}, SSIM {similarity:.8}",
                    stats.mean, stats.p95
                );
                assert!(
                    stats.mean <= 0.15 && stats.p95 <= 0.5 && similarity >= 0.995,
                    "{label}: {stats:?}, SSIM {similarity}"
                );
            }
        }
    }
}

// TC-GOLD-PRESET-001
#[test]
fn syn_look_protects_skin_after_applying_preset() {
    let mt = Mt0::new().unwrap();
    let input = chart_pixels(true);
    let before: Vec<_> = input.iter().map(|&p| mt.mt1(p)).collect();

    // AC-L01-06 part 1: SYN-LOOK + skin_protect = 60 on G3 -> DEC-037(1) pixels Δh_ab ≤ 8°.
    let syn_recipe = json!({
        "id": "syn_skin_protect",
        "ev": 0.0,
        "contrast": 0,
        "lift": 0,
        "orange": 0,
        "wheel": 0,
        "saturation": 0,
        "lut": "syn_look",
    });
    let syn_params = apply(&syn_recipe, &[PresetGroup::Color, PresetGroup::Look], 100);
    assert_eq!(syn_params.look.skin_protect, 60);
    assert!(syn_params.presence.skin_protect);
    assert_eq!(
        syn_params.look.skin_protect_scope,
        SkinProtectScope::ColorStack
    );
    let protected = render(&syn_params, &input, "syn_look");
    let mut skin_pixels = 0;
    for (&a, &b) in before.iter().zip(&protected) {
        let stats = skin_shift_lab(&[a], &[mt.mt1(b)], None).unwrap();
        skin_pixels += stats.pixels;
        assert!(stats.d_hue_deg <= 8.0, "{a:?}: {stats:?}");
    }
    assert!(skin_pixels > 0);

    // AC-L01-06 part 2: preset with HSL orange -30 + group `color` -> color_stack reduces Δh_ab ≥ 50 % vs `lut`.
    let hsl_recipe = json!({
        "id": "hsl_skin_protect",
        "ev": 0.0,
        "contrast": 0,
        "lift": 0,
        "orange": -30,
        "wheel": 0,
        "saturation": 0,
        "lut": "warm",
    });
    let stack = apply(&hsl_recipe, &[PresetGroup::Color], 100);
    assert_eq!(stack.look.skin_protect, 60);
    assert!(stack.presence.skin_protect);
    assert_eq!(stack.look.skin_protect_scope, SkinProtectScope::ColorStack);
    let mut lut = stack.clone();
    lut.look.skin_protect_scope = SkinProtectScope::Lut;
    let stack_pixels = render(&stack, &input, "warm");
    let lut_pixels = render(&lut, &input, "warm");
    let shift = |pixels: &[[f32; 3]]| {
        let lab: Vec<_> = pixels.iter().map(|&p| mt.mt1(p)).collect();
        skin_shift_lab(&before, &lab, None).unwrap().d_hue_deg
    };
    let (stack_shift, lut_shift) = (shift(&stack_pixels), shift(&lut_pixels));
    eprintln!(
        "SYN-LOOK/color_stack: {skin_pixels} skin pixels, Δh_ab stack={stack_shift:.3}°, LUT={lut_shift:.3}°"
    );
    assert!(
        lut_shift > 0.0 && stack_shift <= 0.5 * lut_shift,
        "stack={stack_shift:.3}°, lut={lut_shift:.3}°"
    );

    let mut unprotected = stack.clone();
    unprotected.look.skin_protect = 0;
    let neutral_pixels = render(&unprotected, &input, "warm");
    let mut background_pixels = 0;
    for ((&src, &protected), &neutral) in input.iter().zip(&stack_pixels).zip(&neutral_pixels) {
        if protect_weight(src, None) == 0.0 {
            background_pixels += 1;
            assert_eq!(protected.map(f32::to_bits), neutral.map(f32::to_bits));
        }
    }
    assert!(background_pixels > 0);
}

fn apply(recipe: &Value, groups: &[PresetGroup], amount: u16) -> DevelopParams {
    let mut overlay = BTreeMap::from([
        ("/exposure/ev", recipe["ev"].clone()),
        ("/tone/contrast", recipe["contrast"].clone()),
        ("/curve/lift_blacks", recipe["lift"].clone()),
        ("/hsl/orange/h", recipe["orange"].clone()),
        ("/grading/mids/h", recipe["wheel"].clone()),
        ("/grading/mids/s", recipe["saturation"].clone()),
        ("/look/lut_id", recipe["lut"].clone()),
        ("/look/amount", json!(100)),
    ]);
    let mut params = json!({});
    for (path, value) in &overlay {
        let mut slot = &mut params;
        for key in path.split('/').skip(1) {
            slot = &mut slot[key];
        }
        *slot = value.clone();
    }
    let preset = load_preset(
        &serde_json::to_vec(&json!({
            "schema_version": 1, "id": recipe["id"], "version": "1.0.0",
            "name": {"vi": recipe["id"]}, "amount_default": 100, "skin_protect": 60,
            "groups": ["tone", "color", "look"], "params_schema_version": 2, "params": params,
        }))
        .unwrap(),
    )
    .unwrap()
    .file;
    overlay.retain(|path, _| {
        literaw_preset::rule_of(path)
            .and_then(|(_, group)| group)
            .is_some_and(|group| groups.contains(&group))
    });
    let mut b = overlay
        .into_iter()
        .map(|(p, v)| (p.to_owned(), v))
        .collect();
    let mut ignored = Vec::new();
    apply_skin_protect(&preset, groups, &mut b, &mut ignored);
    assert!(ignored.is_empty());
    let defaults = DevelopParams::defaults_for(SourceKind::Raw);
    let base = serde_json::to_value(&defaults).unwrap();
    let a = b
        .keys()
        .map(|p| (p.clone(), base.pointer(p).cloned().unwrap_or(Value::Null)))
        .collect();
    let plan = ApplyPlan {
        preset_id: preset.id,
        preset_hash: [0; 32],
        groups: groups.to_vec(),
        a,
        b,
        wb_a: None,
    };
    let mut store = ParamStore::new(defaults, SourceKind::Raw);
    store
        .apply_merge_patch(
            &resolve(&plan, f32::from(amount) / 100.0).unwrap(),
            None,
            None,
            ChangeSource::Preset,
        )
        .unwrap();
    store.get().clone()
}

/// 45 DEC-037(1) skin patches (Lab D50 h 42–55°, C* 18–28 at 3 exposures), matching `look_golden.rs`.
#[allow(clippy::cast_possible_truncation)]
fn dec037_skin_patches() -> Vec<[f32; 3]> {
    let to_xyz = mat_mul(
        &bradford_xy(D65_XY, D50_XY).unwrap(),
        &REC2020.rgb_to_xyz().unwrap(),
    );
    let to_work = mat_inv(&to_xyz).unwrap();
    let white = D50_XY.to_xyz().unwrap();
    let mut px = Vec::with_capacity(45);
    for h in [42.5_f64, 45.0, 48.0, 51.0, 54.5] {
        for c in [18.5_f64, 23.0, 27.5] {
            let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
            let fy = (49.496 + 16.0) / 116.0;
            let f = [fy + a / 500.0, fy, fy - b / 200.0];
            let xyz = std::array::from_fn(|i| f[i].powi(3) * white[i]);
            let x = mat_vec(&to_work, xyz).map(|v| v as f32);
            px.extend([0.5, 1.0, 2.0].map(|k: f32| x.map(|v| v * k)));
        }
    }
    px
}

fn chart_pixels(skin: bool) -> Vec<[f32; 3]> {
    let mut pixels: Vec<[f32; 3]> = (0..12u8)
        .flat_map(|row| {
            (0..12u8).map(move |col| {
                let lum = 0.05 + f32::from(row) * 0.039;
                let phase = f32::from(col) * std::f32::consts::TAU / 12.0;
                [0.0, 1.0, 2.0]
                    .map(|i| lum * (1.0 + 0.55 * (phase - i * std::f32::consts::TAU / 3.0).cos()))
            })
        })
        .collect();
    if skin {
        let patches = dec037_skin_patches();
        pixels[..patches.len()].copy_from_slice(&patches);
    }
    pixels
}

#[allow(clippy::cast_possible_truncation)]
fn render(params: &DevelopParams, input: &[[f32; 3]], lut: &str) -> Vec<[f32; 3]> {
    let cube = match lut {
        "warm" => include_bytes!("../../../testdata/golden/look/warm.cube").as_slice(),
        "cross" => include_bytes!("../../../testdata/golden/look/cross.cube").as_slice(),
        "syn_look" => include_bytes!("../../../testdata/golden/look/syn-look.cube").as_slice(),
        _ => panic!("unknown LUT {lut}"),
    };
    let cube = Arc::new(literaw_io::lut::cube::parse(cube).unwrap());
    let (look, missing) = LookResolved::from_look(&params.look, |id| {
        assert_eq!(id, lut);
        Some((Arc::clone(&cube), InputSpace::DisplaySrgb))
    });
    assert!(missing.is_empty());
    let ev = ExposureResolved::from_params(&params.exposure, BaseEv::default());
    let exposure: Vec<_> = input.iter().flatten().map(|v| v * ev.gain).collect();
    let cancel = CancellationToken::new();
    let run = |node: &dyn NodeExec, entry: CacheEntry| {
        node.run_cpu(
            params,
            NodeInput {
                inputs: &[Arc::new(entry)],
                roi: Roi {
                    x: 0,
                    y: 0,
                    w: 12,
                    h: 12,
                },
                level: 0,
                quality: Quality::Export,
                cancel: &cancel,
            },
        )
        .unwrap()
    };
    let exposure = CacheEntry::new(
        CachePayload::Cpu(Arc::from(exposure)),
        0,
        NodeId("N07"),
        0,
        String::new(),
    );
    let toned = run(&ToneNode::new(), exposure);
    let curved = run(&CurveNode, toned);
    let CachePayload::Cpu(pixels) = curved.payload else {
        panic!("expected CPU curve output")
    };
    let work = OklabWork::new().unwrap();
    let centers = BandCenters::compute();
    let hsl = HslResolved::from_params(&params.hsl, params.vibrance, params.saturation);
    let grade = GradingResolved::from_params(&params.grading);
    pixels
        .chunks_exact(3)
        .map(|rgb| {
            let x11 = [rgb[0], rgb[1], rgb[2]];
            let colored = hsl_apply(&work, &centers, &hsl, x11.map(f64::from));
            let graded = grade
                .apply(&work, &GRADING_CONSTS, colored)
                .map(|v| v as f32);
            look.apply_with_color_stack(graded, x11, None)
        })
        .collect()
}

/// Gaussian 11×11 window (σ 1.5), measured on normalized L*.
fn ssim(actual: &[[f64; 3]], expected: &[[f64; 3]]) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    let gauss = (-5i32..=5)
        .map(|o| (-0.5 * (f64::from(o) / 1.5).powi(2)).exp())
        .collect::<Vec<_>>();
    let norm = gauss.iter().sum::<f64>().powi(2);
    let (mut sum, mut count) = (0.0, 0.0);
    for y in 0..=SIZE - 11 {
        for x in 0..=SIZE - 11 {
            let mut moments = [0.0; 5];
            for i in 0..121 {
                let at = (y + i / 11) * SIZE + x + i % 11;
                let weight = gauss[i / 11] * gauss[i % 11] / norm;
                let (pa, pb) = (actual[at][0] / 100.0, expected[at][0] / 100.0);
                for (slot, v) in moments.iter_mut().zip([pa, pb, pa * pa, pb * pb, pa * pb]) {
                    *slot += weight * v;
                }
            }
            let [ma, mb, aa, bb, ab] = moments;
            let (va, vb, cov) = (aa - ma * ma, bb - mb * mb, ab - ma * mb);
            sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            count += 1.0;
        }
    }
    sum / count
}
