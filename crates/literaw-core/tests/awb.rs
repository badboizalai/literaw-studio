//! SPEC-P05 T-P05-20 — Auto WB (shades-of-gray p = 6, loại trừ, AutoWbCache) + golden SYN-WB.
#![allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use golden_gen::syn_wb::{WbSet, syn_wb};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::primaries::D65_XY;
use literaw_core::nodes::demosaic::CLIP_FRAC;
use literaw_core::nodes::wb::{self, TEMP_RANGE, TINT_RANGE, WbResolved, WbSource};
use literaw_core::params::{Wb, WbMode};
use literaw_core::stats::awb::{AWB_CONSTS_V1, AutoWbCache, auto_wb};
use literaw_testkit::tone_metrics::angular_error_deg;

fn syn_wb_model(set: &WbSet) -> CameraColorModel {
    let dng = &set.dng;
    let mats = DngMatrices {
        cm: [Some(dng.cm1_stda), Some(dng.cm2_d65)],
        fm: [Some(dng.fm1_stda), Some(dng.fm2_d65)],
        illum_cct: [Some(dng.illum1_cct), Some(dng.illum2_cct)],
    };
    CameraColorModel::new(MatrixSource::DngTags, mats).unwrap()
}

/// Superpixel RGGB (2×2 → 1 pixel RGBA camera-native, A = bitmask clip giống N04 finalize).
fn demosaic_rggb_l3(mosaic: &[f32], w: usize, h: usize) -> Vec<[f32; 4]> {
    let (sw, sh) = (w / 2, h / 2);
    let mut out = Vec::with_capacity(sw * sh);
    for oy in 0..sh {
        for ox in 0..sw {
            let r = mosaic[(2 * oy) * w + (2 * ox)];
            let g1 = mosaic[(2 * oy) * w + (2 * ox + 1)];
            let g2 = mosaic[(2 * oy + 1) * w + (2 * ox)];
            let b = mosaic[(2 * oy + 1) * w + (2 * ox + 1)];
            let bits = u8::from(r >= CLIP_FRAC)
                | (u8::from(g1 >= CLIP_FRAC || g2 >= CLIP_FRAC) << 1)
                | (u8::from(b >= CLIP_FRAC) << 2);
            out.push([r, 0.5 * (g1 + g2), b, f32::from(bits)]);
        }
    }
    out
}

fn as_shot_d65(model: &CameraColorModel) -> [f32; 3] {
    let cn = model.neutral_for_xy(D65_XY).unwrap();
    [(1.0 / cn[0]) as f32, 1.0, (1.0 / cn[2]) as f32]
}

fn neutral_from_mul(mul: [f32; 3]) -> [f64; 3] {
    [
        f64::from(mul[1]) / f64::from(mul[0]),
        1.0,
        f64::from(mul[1]) / f64::from(mul[2]),
    ]
}

fn assert_same_bits(expected: WbResolved, actual: WbResolved) {
    assert_eq!(expected.source, actual.source);
    assert_eq!(expected.mul.map(f32::to_bits), actual.mul.map(f32::to_bits));
    assert_eq!(expected.temp_k.to_bits(), actual.temp_k.to_bits());
    assert_eq!(expected.tint.to_bits(), actual.tint.to_bits());
}

// TC-GOLD-TONE-001: SYN-WB (12 illuminants × 3 Duv) — median ≤ 3°, max ≤ 8°,
// da 40% khung không kéo lệch > 2°, 2 lần chạy bit-identical.
#[test]
fn tc_gold_tone_001_syn_wb_angular_error_and_determinism() {
    let set = syn_wb(1).unwrap();
    let model = syn_wb_model(&set);
    let d65_as_shot = as_shot_d65(&model);
    let sw = set.width / 2;
    let skin_rows_l3 = (set.height / 2) * 40 / 100;

    let mut errors = Vec::with_capacity(set.cases.len());
    let mut max_skin_shift = 0.0_f64;

    for case in &set.cases {
        let img = demosaic_rggb_l3(&case.mosaic, set.width, set.height);
        let r1 = auto_wb(&img, d65_as_shot, &model, &AWB_CONSTS_V1);
        let r2 = auto_wb(&img, d65_as_shot, &model, &AWB_CONSTS_V1);

        // Bit-identical across 2 runs
        assert_eq!(r1.source, WbSource::Auto);
        assert_same_bits(r1, r2);

        // Within slider range
        assert!(
            (f64::from(TEMP_RANGE.0)..=f64::from(TEMP_RANGE.1)).contains(&r1.temp_k),
            "temp_k out of range: {}",
            r1.temp_k
        );
        assert!(
            (f64::from(TINT_RANGE.0)..=f64::from(TINT_RANGE.1)).contains(&r1.tint),
            "tint out of range: {}",
            r1.tint
        );

        let est = neutral_from_mul(r1.mul);
        let err = angular_error_deg(est, case.neutral);
        errors.push(err);

        // Skin 40% bias check: compare full frame (40% skin) vs frame without skin rows
        let no_skin = &img[skin_rows_l3 * sw..];
        let r_no_skin = auto_wb(no_skin, d65_as_shot, &model, &AWB_CONSTS_V1);
        let shift = angular_error_deg(est, neutral_from_mul(r_no_skin.mul));
        max_skin_shift = max_skin_shift.max(shift);
    }

    errors.sort_by(f64::total_cmp);
    let n = errors.len();
    let median = 0.5 * (errors[(n - 1) / 2] + errors[n / 2]);
    let max_err = errors[n - 1];

    assert!(
        median <= 3.0,
        "SYN-WB median angular error {median:.3}° > 3.0° (max={max_err:.3}°)"
    );
    assert!(
        max_err <= 8.0,
        "SYN-WB max angular error {max_err:.3}° > 8.0° (median={median:.3}°)"
    );
    assert!(
        max_skin_shift <= 2.0,
        "SYN-WB 40% skin bias {max_skin_shift:.3}° > 2.0°"
    );
}

// TC-GOLD-TONE-001 (cache & resolve): AutoWbCache hit/miss/eviction & wb::resolve integration
#[test]
fn tc_gold_tone_001_auto_wb_cache() {
    let set = syn_wb(1).unwrap();
    let model = syn_wb_model(&set);
    let d65_as_shot = as_shot_d65(&model);
    let img = demosaic_rggb_l3(&set.cases[0].mosaic, set.width, set.height);

    let cache = AutoWbCache::new(2);
    assert!(cache.is_empty());

    let calls = AtomicUsize::new(0);
    let k1 = [1u8; 32];
    let k2 = [2u8; 32];
    let k3 = [3u8; 32];

    let r1 = cache.get_or_compute(k1, || {
        calls.fetch_add(1, Ordering::Relaxed);
        auto_wb(&img, d65_as_shot, &model, &AWB_CONSTS_V1)
    });
    let r1_hit = cache.get_or_compute(k1, || {
        calls.fetch_add(1, Ordering::Relaxed);
        panic!("cache should hit");
    });
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(r1.mul.map(f32::to_bits), r1_hit.mul.map(f32::to_bits));
    assert_eq!(cache.len(), 1);

    // LRU eviction when capacity = 2
    cache.insert(k2, r1);
    let _ = cache.get(&k1); // touch k1 so k2 becomes LRU
    cache.insert(k3, r1);
    assert_eq!(cache.len(), 2);
    assert!(cache.get(&k1).is_some());
    assert!(cache.get(&k2).is_none());
    assert!(cache.get(&k3).is_some());

    // Integration with wb::resolve(WbMode::Auto)
    let resolved = wb::resolve(
        &Wb {
            mode: WbMode::Auto,
            ..Wb::default()
        },
        Some(d65_as_shot),
        &model,
        cache.get(&k1),
    );
    assert_eq!(resolved, r1);

    cache.clear();
    assert!(cache.is_empty());
}

// REQ-P05-05: exclusions (clip, dark, high chroma) & edge cases (empty/all-clipped/NaN/clamp)
#[test]
fn tc_gold_tone_001_exclusions_and_edge_cases() {
    let set = syn_wb(1).unwrap();
    let model = syn_wb_model(&set);
    let d65_as_shot = as_shot_d65(&model);

    // 1. Clipped bright magenta pixels must be excluded when A != 0
    let mut img = vec![[0.2, 0.25, 0.3, 0.0]; 400];
    for px in img.iter_mut().take(100) {
        *px = [10.0, 0.5, 10.0, 5.0]; // clipped (A = 5)
    }
    let r = auto_wb(&img, d65_as_shot, &model, &AWB_CONSTS_V1);
    let est = neutral_from_mul(r.mul);
    let expected = [0.2 / 0.25, 1.0, 0.3 / 0.25];
    assert!(
        angular_error_deg(est, expected) < 0.5,
        "clipped pixels leaked into AWB: est={est:?} expected={expected:?}"
    );

    // 2. Top 5% high-chroma pixels must be excluded (4% bright saturated red on 96% neutral)
    let mut img_chroma = vec![[0.2, 0.25, 0.2, 0.0]; 500];
    for px in img_chroma.iter_mut().take(20) {
        *px = [0.6, 0.05, 0.05, 0.0];
    }
    let r_chroma = auto_wb(&img_chroma, d65_as_shot, &model, &AWB_CONSTS_V1);
    assert!(
        angular_error_deg(neutral_from_mul(r_chroma.mul), [0.8, 1.0, 0.8]) < 0.5,
        "top-5% chroma leaked into AWB"
    );

    // 3. Extreme illuminant clamps to slider range [TEMP_RANGE] × [TINT_RANGE]
    let extreme = vec![[1.0, 0.05, 0.01, 0.0]; 200];
    let r_ext = auto_wb(&extreme, d65_as_shot, &model, &AWB_CONSTS_V1);
    assert!((f64::from(TEMP_RANGE.0)..=f64::from(TEMP_RANGE.1)).contains(&r_ext.temp_k));
    assert!((f64::from(TINT_RANGE.0)..=f64::from(TINT_RANGE.1)).contains(&r_ext.tint));

    // 4. Empty / all-clipped / NaN inputs & invalid as_shot never panic and stay finite & in-range
    for bad in [
        vec![],
        vec![[1.0, 1.0, 1.0, 7.0]; 64],
        vec![[f32::NAN, f32::INFINITY, -1.0, 0.0]; 64],
    ] {
        for as_shot in [d65_as_shot, [0.0, 0.0, 0.0], [f32::NAN, 1.0, -1.0]] {
            let r = auto_wb(&bad, as_shot, &model, &AWB_CONSTS_V1);
            assert_eq!(r.source, WbSource::Auto);
            assert!(r.mul.iter().all(|c| c.is_finite() && *c > 0.0));
            assert!((f64::from(TEMP_RANGE.0)..=f64::from(TEMP_RANGE.1)).contains(&r.temp_k));
            assert!((f64::from(TINT_RANGE.0)..=f64::from(TINT_RANGE.1)).contains(&r.tint));
        }
    }
}

// TC-PERF-TONE-003: L3 of 24MP (750×500 = 375k px) compute ≤ 20 ms (enforced in release build)
#[test]
fn tc_perf_tone_003_l3_24mp_budget() {
    let set = syn_wb(1).unwrap();
    let model = syn_wb_model(&set);
    let d65_as_shot = as_shot_d65(&model);
    let small = demosaic_rggb_l3(&set.cases[0].mosaic, set.width, set.height);

    // Tile small L3 image up to 750×500 (24MP L3)
    let n_l3 = 750 * 500;
    let img: Vec<[f32; 4]> = small.iter().copied().cycle().take(n_l3).collect();

    // Warmup
    let r0 = auto_wb(&img, d65_as_shot, &model, &AWB_CONSTS_V1);
    let elapsed_ms = (0..5)
        .map(|_| {
            let start = Instant::now();
            let result = auto_wb(&img, d65_as_shot, &model, &AWB_CONSTS_V1);
            let elapsed_ms = start.elapsed().as_secs_f64() * 1e3;
            assert_same_bits(r0, result);
            elapsed_ms
        })
        .fold(f64::INFINITY, f64::min);
    eprintln!("TC-PERF-TONE-003: L3 750x500 AWB min of 5: {elapsed_ms:.2} ms");
    #[cfg(not(debug_assertions))]
    assert!(
        elapsed_ms <= 20.0,
        "TC-PERF-TONE-003: L3 750x500 AWB took {elapsed_ms:.2} ms > 20 ms"
    );
}
