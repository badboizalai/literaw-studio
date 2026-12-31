//! SPEC-L03 T-L03-02 — bất biến toán của N16 CPU tham chiếu (contracts/effects-math.md §8).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::many_single_char_names, // ký hiệu của hợp đồng
    clippy::unnecessary_wraps, // chữ ký của `source_to_view`
    clippy::unwrap_used
)]

use std::sync::Arc;

use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::DRT_V1;
use literaw_core::graph::{CacheKey, Roi};
use literaw_core::nodes::effects::cpu_ref::{
    EffectsFrame, EffectsOutput, GrainField, apply, pcg3d, prepare_light,
};
use literaw_core::params::{Effects, GlowMode};
use literaw_core::pyramid::LinearImage;
use literaw_core::tiles::global::GlobalData;

const HASH: &str = "b3:00112233445566778899aabbccddeeff";
const LUMA: [f64; 3] = [0.2627, 0.6780, 0.0593];
/// Khung V 61 MP.
const V61: (u32, u32) = (9504, 6336);

fn luma(px: &[f32]) -> f64 {
    (0..3).map(|c| LUMA[c] * f64::from(px[c])).sum()
}

fn identity(s: [f64; 2]) -> Option<[f64; 2]> {
    Some(s)
}

fn frame(roi: Roi, level: u8, size: (u32, u32)) -> EffectsFrame<'static> {
    EffectsFrame {
        roi,
        level,
        source_size: size,
        view_size: size,
        resize_scale: 1.0,
        source_fast_hash: HASH,
        source_to_view: &identity,
    }
}

fn roi(x: u32, y: u32, w: u32, h: u32) -> Roi {
    Roi { x, y, w, h }
}

fn flat(px: [f32; 3], n: u32) -> Arc<[f32]> {
    px.iter().copied().cycle().take(n as usize * 3).collect()
}

fn bits(px: &[f32]) -> Vec<u32> {
    px.iter().map(|v| v.to_bits()).collect()
}

fn l3_image(w: u32, h: u32, rgb: &[f32]) -> LinearImage {
    let data = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| [p[0], p[1], p[2], 1.0]);
    LinearImage {
        w,
        h,
        data: data.collect(),
    }
}

fn light(l3: &LinearImage, e: &Effects, view: (u32, u32)) -> GlobalData<LinearImage> {
    GlobalData {
        key: CacheKey([0; 32]),
        textures: prepare_light(l3, e, view),
        stats: vec![],
    }
}

/// Chạy N16 ngay trên lưới L3: tâm pixel trùng tâm texel nên `up()` trả đúng field.
fn run_l3(w: u32, h: u32, rgb: &Arc<[f32]>, e: &Effects) -> EffectsOutput {
    let size = (w * 8, h * 8);
    let fields = light(&l3_image(w, h, rgb), e, size);
    apply(rgb, e, &frame(roi(0, 0, w, h), 3, size), Some(&fields)).unwrap()
}

fn all_on(mode: GlowMode) -> Effects {
    let mut e = Effects::default();
    e.glow.amount = 60;
    e.glow.mode = mode;
    e.halation.amount = 70;
    e.vignette.amount = -40;
    e.grain.amount = 50;
    e
}

fn grain_only(amount: i16) -> Effects {
    let mut e = Effects::default();
    e.grain.amount = amount;
    e
}

fn mean_std(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
    (mean, var.sqrt())
}

fn correlation(a: impl Iterator<Item = (f64, f64)>) -> f64 {
    let (x, y): (Vec<f64>, Vec<f64>) = a.unzip();
    let ((mx, sx), (my, sy)) = (mean_std(&x), mean_std(&y));
    let cov = x.iter().zip(&y).map(|(a, b)| (a - mx) * (b - my));
    cov.sum::<f64>() / x.len() as f64 / (sx * sy)
}

/// Ψ của kết quả grain trên xám `Ψ(Y) = y`.
fn grain_psi(e: &Effects, y: f32, area: Roi, hash: &'static str) -> Vec<f64> {
    let src = flat([perceptual_luma_inv(&DRT_V1, y); 3], area.w * area.h);
    let f = EffectsFrame {
        source_fast_hash: hash,
        ..frame(area, 0, V61)
    };
    let out = apply(&src, e, &f, None).unwrap();
    let px = out.pixels.as_chunks::<3>().0.iter();
    px.map(|p| f64::from(perceptual_luma(&DRT_V1, *p)))
        .collect()
}

// TC-UNIT-FX-001: neutral trả đúng handle, kể cả khi đầu vào có NaN và tham số phụ khác mặc định
#[test]
fn neutral_returns_the_input_handle() {
    let src: Arc<[f32]> = Arc::from([f32::NAN, f32::INFINITY, -0.0, 8.0, -1.0, 0.5]);
    let mut e = Effects::default();
    e.grain.size = 90;
    e.vignette.highlights = 100;
    e.glow.mode = GlowMode::Orton;
    e.halation.radius = 100;
    let out = apply(&src, &e, &frame(roi(0, 0, 2, 1), 0, (2, 1)), None).unwrap();
    assert!(Arc::ptr_eq(&out.pixels, &src));
    assert_eq!((out.non_finite, out.orton_clamped), (0, 0));
    assert!(prepare_light(&l3_image(1, 1, &[1.0; 3]), &e, (8, 8)).is_empty());
}

// TC-UNIT-FX-001: điểm không có tọa độ V bỏ vignette và grain, giữ bit
#[test]
fn unmapped_pixels_skip_view_effects() {
    let src: Arc<[f32]> = Arc::from([0.2, -0.0, 0.7, 3.0, 0.1, 0.4]);
    let mut e = grain_only(100);
    e.vignette.amount = -100;
    let f = EffectsFrame {
        source_to_view: &|_| None,
        ..frame(roi(0, 0, 2, 1), 0, (2, 1))
    };
    assert_eq!(bits(&apply(&src, &e, &f, None).unwrap().pixels), bits(&src));
}

// TC-UNIT-FX-001: glow/halation bật mà thiếu field, hoặc sai cỡ buffer, là lỗi chứ không bỏ qua âm thầm
#[test]
fn missing_light_or_wrong_size_is_an_error() {
    let src = flat([0.2; 3], 4);
    let f = frame(roi(0, 0, 2, 2), 0, (2, 2));
    assert!(apply(&src, &all_on(GlowMode::Bloom), &f, None).is_err());
    let short = flat([0.2; 3], 3);
    assert!(apply(&short, &grain_only(10), &f, None).is_err());
}

// TC-UNIT-FX-002: NaN/Inf thành 0 và được đếm; highlight Y = 8 vẫn trên 1
#[test]
fn non_finite_is_cleaned_and_highlights_survive() {
    let (w, h) = (32, 32);
    let mut rgb = vec![0.18_f32; (w * h * 3) as usize];
    rgb[0] = f32::NAN;
    rgb[100] = f32::INFINITY;
    rgb[200] = f32::NEG_INFINITY;
    let bright = (16 * w + 16) as usize * 3;
    rgb[bright..bright + 3].fill(8.0);
    let src: Arc<[f32]> = rgb.into();
    for mode in [GlowMode::Bloom, GlowMode::Orton] {
        let mut glow = Effects::default();
        glow.glow.amount = 60;
        glow.glow.mode = mode;
        for e in [glow, all_on(mode)] {
            let out = run_l3(w, h, &src, &e);
            assert!(out.pixels.iter().all(|v| v.is_finite()));
            assert_eq!(out.non_finite, 3);
            assert!(luma(&out.pixels[bright..]) > 1.0, "{mode:?}");
        }
    }
}

// TC-UNIT-FX-002: tràn số ở kết quả cũng thành 0 và được đếm
#[test]
fn overflowing_output_is_cleaned() {
    let src: Arc<[f32]> = Arc::from([f32::MAX, 0.0, 0.0]);
    let mut e = Effects::default();
    e.vignette.amount = 100;
    let f = EffectsFrame {
        source_to_view: &|_| Some([0.0, 0.0]),
        ..frame(roi(0, 0, 1, 1), 0, (100, 100))
    };
    let out = apply(&src, &e, &f, None).unwrap();
    assert_eq!(&*out.pixels, &[0.0; 3]);
    assert_eq!(out.non_finite, 1);
}

// Hợp đồng §7 (golden: TC-GOLD-FX-001): tâm giữ bit, góc đạt 2^(2a), highlights = 100 giữ vùng sáng
#[test]
fn vignette_gain_follows_the_contract() {
    let mut e = Effects::default();
    e.vignette.amount = -60;
    e.vignette.midpoint = 0;
    e.vignette.feather = 0;
    let at = |e: &Effects, x: u32, y: u32, v: f32| {
        let f = frame(roi(x, y, 1, 1), 0, (600, 400));
        apply(&flat([v; 3], 1), e, &f, None).unwrap().pixels[0] / v
    };
    assert_eq!(at(&e, 300, 200, 0.2), 1.0);
    let corner = 2.0_f32.powf(-1.2);
    for (x, y) in [(0, 0), (599, 0), (0, 399), (599, 399)] {
        assert!((at(&e, x, y, 0.2) / corner - 1.0).abs() < 1e-5);
    }
    // roundness 100: cùng bán kính px theo x và y; −100: q = 8, gần chữ nhật.
    e.vignette.feather = 100;
    e.vignette.roundness = 100;
    let (gx, gy) = (at(&e, 300 + 180, 200, 0.2), at(&e, 300, 200 + 180, 0.2));
    assert!(gx < 0.95 && (gx - gy).abs() < 1e-3, "{gx} {gy}");
    e.vignette.roundness = -100;
    // Cùng đường đồng mức q = 8: (0,8; 0) và 0,8·2^(−1/8)·(1; 1).
    let (side, diag) = (at(&e, 540, 200, 0.2), at(&e, 520, 347, 0.2));
    assert!(side < 0.95 && (side - diag).abs() < 5e-3, "{side} {diag}");
    // Góc: d = 2^(1/8), m = 0,35, w = 1,2 ⇒ f = 0,7115, G = 2^(−1,2·f).
    e.vignette.highlights = 0;
    let dark = at(&e, 0, 0, 0.05);
    assert!((dark - 0.553).abs() < 5e-3, "{dark}");
    e.vignette.highlights = 100;
    assert!((at(&e, 0, 0, perceptual_luma_inv(&DRT_V1, 1.0)) - 1.0).abs() <= 0.01);
    // Ψ < 0,6: giữ highlight không đổi gain.
    assert_eq!(at(&e, 0, 0, 0.05), dark);
}

// TC-UNIT-FX-004: véc-tơ kiểm pcg3d tính độc lập bằng số nguyên lớn (khóa cho WGSL T-L03-04)
#[test]
fn pcg3d_matches_reference_vectors() {
    let cases = [
        ([0, 0, 0], [2_611_992_518, 2_833_812_075, 1_058_359_340]),
        ([1, 2, 3], [4_204_755_366, 1_223_881_804, 1_500_469_937]),
        // Ô lưới âm: i32 → u32 giữ bit.
        (
            [u32::MAX, 0, 0x9E37_79B9],
            [2_531_390_273, 1_317_513_624, 3_630_363_891],
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(pcg3d(input), expected, "{input:?}");
    }
}

// TC-UNIT-FX-004: σ(Ψ) = 0,05 ±5 %, trung bình ±0,2 % trên xám Ψ = 0,5 với tọa độ V của khung 61 MP
#[test]
fn grain_sigma_and_mean_on_mid_grey() {
    let psi = grain_psi(&grain_only(50), 0.5, roi(3000, 2000, 2048, 1024), HASH);
    let (mean, sigma) = mean_std(&psi);
    assert!((sigma / 0.05 - 1.0).abs() <= 0.05, "sigma {sigma}");
    assert!((mean / 0.5 - 1.0).abs() <= 0.002, "mean {mean}");
}

// TC-UNIT-FX-004: chuẩn hóa giữ σ ở mọi roughness, và footprint đổi σ đúng κ khi còn đủ octave
#[test]
fn grain_field_is_unit_variance() {
    let sigma = |size: i16, roughness: i16, footprint: f64| {
        let mut e = grain_only(50);
        e.grain.size = size;
        e.grain.roughness = roughness;
        let field = GrainField::resolve(&e.grain, HASH, V61, footprint).unwrap();
        let n: Vec<f64> = (0..1_000_000)
            .map(|i| f64::from(field.noise([(i % 1000) as f32 * 1.7, (i / 1000) as f32 * 1.7])))
            .collect();
        mean_std(&n).1
    };
    for roughness in [0, 50, 100] {
        let s = sigma(25, roughness, 1.0);
        assert!((s - 1.0).abs() <= 0.05, "roughness {roughness}: {s}");
    }
    let c = 9504.0 * 1.5e-4 * 2.0;
    let s = sigma(25, 50, 1.5 * c);
    assert!((s * 1.5 - 1.0).abs() <= 0.05, "kappa {s}");
    // Không còn octave nào khi ô lớn nhất nhỏ hơn p/2.
    assert!(GrainField::resolve(&grain_only(50).grain, HASH, V61, 2.1 * c).is_none());
}

// TC-UNIT-FX-004: tối Ψ = 0,02 hạt yếu ≤ 20 %; hạt giữ tỉ lệ RGB; đen tuyệt đối không âm, không ngả màu
#[test]
fn grain_follows_luminance_and_keeps_chroma() {
    let area = roi(1000, 1000, 512, 512);
    let dark = mean_std(&grain_psi(&grain_only(50), 0.02, area, HASH)).1;
    let mid = mean_std(&grain_psi(&grain_only(50), 0.5, area, HASH)).1;
    assert!(dark > 0.0 && dark <= 0.2 * mid, "{dark} vs {mid}");

    let f = frame(area, 0, V61);
    let src = flat([0.4, 0.2, 0.1], area.w * area.h);
    let out = apply(&src, &grain_only(100), &f, None).unwrap();
    assert_ne!(bits(&out.pixels), bits(&src));
    for p in out.pixels.as_chunks::<3>().0 {
        assert!((p[0] / p[1] - 2.0).abs() < 1e-5 && (p[1] / p[2] - 2.0).abs() < 1e-5);
    }
    let black = apply(&flat([0.0; 3], area.w * area.h), &grain_only(100), &f, None);
    let black = black.unwrap();
    for p in black.pixels.as_chunks::<3>().0 {
        assert!(p[0] >= 0.0 && p[0] == p[1] && p[1] == p[2], "{p:?}");
    }
}

// TC-UNIT-FX-004: lặp lại và chia tile trùng bit; phần sáng vượt miền Ψ giữ nguyên
#[test]
fn grain_is_deterministic_across_runs_and_tiles() {
    let e = grain_only(50);
    let area = roi(4000, 3000, 128, 96);
    let y_max = perceptual_luma_inv(&DRT_V1, 1.0);
    let src = flat([0.2, 0.3, 0.1], area.w * area.h);
    let full = apply(&src, &e, &frame(area, 0, V61), None).unwrap().pixels;
    for _ in 0..2 {
        let again = apply(&src, &e, &frame(area, 0, V61), None).unwrap();
        assert_eq!(bits(&again.pixels), bits(&full));
    }
    let tile = roi(4000 + 37, 3000 + 11, 50, 40);
    let part = flat([0.2, 0.3, 0.1], tile.w * tile.h);
    let part = apply(&part, &e, &frame(tile, 0, V61), None).unwrap().pixels;
    for y in 0..tile.h as usize {
        let a = ((y + 11) * area.w as usize + 37) * 3;
        let b = y * tile.w as usize * 3;
        let n = tile.w as usize * 3;
        assert_eq!(bits(&full[a..a + n]), bits(&part[b..b + n]));
    }
    let hdr = flat([y_max + 100.0; 3], area.w * area.h);
    let hdr = apply(&hdr, &e, &frame(area, 0, V61), None).unwrap();
    assert!(hdr.pixels.iter().all(|&v| v >= 100.0));
}

// TC-UNIT-FX-004: seed 0 lấy theo ảnh (virtual copy trùng field), seed đã lưu thắng, ảnh khác không tương quan
#[test]
fn grain_seed_rules() {
    let area = roi(500, 500, 1024, 512);
    let other = "b3:00112233445566778899aabbccddee00";
    let mut saved = grain_only(50);
    saved.grain.seed = 0xccdd_eeff ^ 0x9E37_79B9;
    let a = grain_psi(&grain_only(50), 0.5, area, HASH);
    assert_eq!(a, grain_psi(&grain_only(50), 0.5, area, HASH));
    assert_eq!(a, grain_psi(&saved, 0.5, area, other));
    let b = grain_psi(&grain_only(50), 0.5, area, other);
    let r = correlation(a.into_iter().zip(b));
    assert!(r.abs() < 0.02, "cross-correlation {r}");
}

// TC-UNIT-FX-006: |tự tương quan| < 0,02 ở mọi độ dời ≥ 4c (không lát gạch) trên tọa độ khung 61 MP
#[test]
fn grain_does_not_repeat() {
    let area = roi(2000, 1000, 2048, 1024);
    let (w, h) = (area.w as usize, area.h as usize);
    let psi = grain_psi(&grain_only(50), 0.5, area, HASH);
    let at_lag = |dx: usize, dy: usize| {
        let pairs = (0..h - dy).flat_map(|y| (0..w - dx).map(move |x| (y, x)));
        correlation(pairs.map(|(y, x)| (psi[y * w + x], psi[(y + dy) * w + x + dx])))
    };
    // c = 2,85 px ⇒ 4c = 11,4 px.
    for lag in [12, 16, 31, 64, 128, 256] {
        for (dx, dy) in [(lag, 0), (0, lag), (lag, lag)] {
            let r = at_lag(dx, dy);
            assert!(r.abs() < 0.02, "lag ({dx},{dy}): {r}");
        }
    }
    assert!(
        at_lag(1, 0) > 0.3,
        "hạt phải có kích thước, không phải nhiễu trắng"
    );
}

/// Ảnh L3 đen với các xung `(x, y, độ sáng)`.
fn impulses(w: u32, h: u32, spots: &[(u32, u32, f32)]) -> Arc<[f32]> {
    let mut rgb = vec![0.0_f32; (w * h * 3) as usize];
    for &(x, y, v) in spots {
        let i = (y * w + x) as usize * 3;
        rgb[i..i + 3].fill(v);
    }
    rgb.into()
}

fn added_luma(out: &EffectsOutput, src: &[f32]) -> Vec<f64> {
    let px = out.pixels.as_chunks::<3>().0.iter();
    px.zip(src.as_chunks::<3>().0)
        .map(|(o, s)| luma(o) - luma(s))
        .collect()
}

// TC-UNIT-FX-007: bloom giữ năng lượng ±2 %, luma ngoài bán kính 3σ ≤ 2 %
#[test]
fn bloom_conserves_energy() {
    let n = 256;
    for radius in [0, 10, 30, 60, 100] {
        // Vị trí lệch pha khác nhau so với lưới các mức thô.
        for (x, y) in [(128, 128), (121, 134), (127, 115)] {
            let src = impulses(n, n, &[(x, y, 50.0)]);
            let mut e = Effects::default();
            e.glow.amount = 60;
            e.glow.radius = radius;
            let added = added_luma(&run_l3(n, n, &src, &e), &src);
            // Xung rất sáng: w = 1 − Y_t/Y.
            let bright = 50.0 - f64::from(perceptual_luma_inv(&DRT_V1, 0.7));
            let total: f64 = added.iter().sum();
            let want = 0.6 * 0.6 * bright;
            assert!(
                (total / want - 1.0).abs() <= 0.02,
                "r{radius}: {total} {want}"
            );
            let sigma = f64::from(n) * (0.002 + 0.05 * f64::from(radius) / 100.0);
            let outside = added.iter().enumerate().filter(|(i, _)| {
                let (px, py) = (*i as u32 % n, *i as u32 / n);
                f64::from(px.abs_diff(x)).hypot(f64::from(py.abs_diff(y))) > 3.0 * sigma
            });
            let tail: f64 = outside.map(|(_, v)| v).sum();
            assert!(
                tail <= 0.02 * total,
                "r{radius} ({x},{y}): {}",
                tail / total
            );
        }
    }
}

// TC-UNIT-FX-007: dưới ngưỡng bloom không thêm gì; Orton sáng lên và giữ highlight HDR
#[test]
fn bloom_threshold_and_orton_hdr() {
    let mut e = Effects::default();
    e.glow.amount = 100;
    let y_t = perceptual_luma_inv(&DRT_V1, 0.7);
    let dim = flat([0.45 * y_t; 3], 64 * 64);
    assert_eq!(bits(&run_l3(64, 64, &dim, &e).pixels), bits(&dim));

    e.glow.mode = GlowMode::Orton;
    let mut rgb = vec![0.18_f32; 64 * 64 * 3];
    let spot = (32 * 64 + 32) * 3;
    rgb[spot..spot + 3].copy_from_slice(&[12.0, 8.0, 6.0]);
    let src: Arc<[f32]> = rgb.into();
    let out = run_l3(64, 64, &src, &e);
    for (o, s) in out.pixels.iter().zip(src.iter()) {
        assert!(*o >= s * 0.999, "{o} < {s}");
    }
    assert!(out.pixels[0] > 0.18 * 1.05);
    assert!(out.pixels[spot] >= 11.9);
}

// TC-UNIT-FX-007: glow chia tile ở L0 trùng bit với toàn khung (field lấy theo tọa độ toàn ảnh)
#[test]
fn light_fields_are_tile_independent() {
    let (w, h) = (24, 16);
    let size = (w * 8, h * 8);
    let e = {
        let mut e = all_on(GlowMode::Bloom);
        e.grain.amount = 0;
        e
    };
    let fields = light(&l3_image(w, h, &impulses(w, h, &[(12, 8, 6.0)])), &e, size);
    let src = flat([0.1, 0.2, 0.3], size.0 * size.1);
    let full = apply(
        &src,
        &e,
        &frame(roi(0, 0, size.0, size.1), 0, size),
        Some(&fields),
    );
    let full = full.unwrap().pixels;
    let tile = roi(70, 50, 40, 30);
    let part = flat([0.1, 0.2, 0.3], tile.w * tile.h);
    let part = apply(&part, &e, &frame(tile, 0, size), Some(&fields)).unwrap();
    for y in 0..tile.h {
        let a = ((y + tile.y) * size.0 + tile.x) as usize * 3;
        let (b, n) = ((y * tile.w) as usize * 3, tile.w as usize * 3);
        assert_eq!(bits(&full[a..a + n]), bits(&part.pixels[b..b + n]));
    }
}

// TC-UNIT-FX-008: ba đốm Y = 4 — ngoài 3σ_h/8 + 2 texel giữ bit (kể cả −0), trong vùng có quầng đủ năng lượng
#[test]
fn halation_has_finite_support() {
    let (w, h) = (256, 192);
    let spots = [(80, 90, 4.0), (91, 100, 4.0), (170, 70, 4.0)];
    let mut rgb = impulses(w, h, &spots).to_vec();
    rgb[..3].copy_from_slice(&[-0.0, 0.01, -0.02]);
    let src: Arc<[f32]> = rgb.into();
    for radius in [0, 40, 100] {
        let mut e = Effects::default();
        e.halation.amount = 70;
        e.halation.radius = radius;
        let out = run_l3(w, h, &src, &e);
        let sigma = f64::from(w) * (0.001 + 0.02 * f64::from(radius) / 100.0);
        let mut kept = 0;
        for i in 0..(w * h) {
            let (x, y) = (i % w, i / w);
            let near = spots
                .iter()
                .any(|s| f64::from(x.abs_diff(s.0).max(y.abs_diff(s.1))) <= 3.0 * sigma + 2.0);
            let p = i as usize * 3;
            if !near {
                assert_eq!(
                    bits(&out.pixels[p..p + 3]),
                    bits(&src[p..p + 3]),
                    "({x},{y})"
                );
                kept += 1;
            }
        }
        assert!(kept > 0);
        let added: f64 = added_luma(&out, &src).iter().sum();
        let e_sum = 3.0 * (4.0 - f64::from(perceptual_luma_inv(&DRT_V1, 0.8)));
        assert!((added / (1.5 * 0.7 * e_sum) - 1.0).abs() < 1e-3, "{added}");
        // Quầng đỏ cam: R > G > B.
        let p = (90 * w + 81) as usize * 3;
        let halo = &out.pixels[p..p + 3];
        assert!(radius == 0 || (halo[0] > halo[1] && halo[1] > halo[2] && halo[2] > 0.0));
    }
}

// TC-UNIT-FX-008: fixture hoàn toàn dưới Ψ⁻¹(0,80) giữ bit
#[test]
fn halation_below_threshold_is_bit_exact() {
    let y_h = perceptual_luma_inv(&DRT_V1, 0.8);
    let src: Arc<[f32]> = (0..64 * 64 * 3)
        .map(|i| {
            if i % 7 == 0 {
                -0.0
            } else {
                y_h * 0.98 * (i % 97) as f32 / 97.0
            }
        })
        .collect();
    let mut e = Effects::default();
    e.halation.amount = 100;
    e.halation.radius = 100;
    assert_eq!(bits(&run_l3(64, 64, &src, &e).pixels), bits(&src));
}
