// TC-UNIT-OPT-003 — N02 vignette trên CFA: gain theo r, kẹp [1/8, 8], v = 0/disabled ⇒ bỏ qua (T-P10-10).
#![allow(clippy::float_cmp)] // bỏ qua phải bit-identical
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // ảnh test nhỏ 64×64

use literaw_core::geom::VignetteParamsGpu;
use literaw_core::nodes::lens_vignette::{apply_vignette_cfa, vignette_gain};
use literaw_core::optics::VignetteModel;

const W: usize = 64;
const H: usize = 64;
const K: [f32; 4] = [0.3, -0.1, 0.02, 0.0];

fn params(k: [f32; 4], v: f32, enabled: u32) -> VignetteParamsGpu {
    VignetteParamsGpu {
        center: [31.5, 31.5],
        r_norm: 40.0,
        v,
        k,
        enabled,
        _pad: [0; 3],
    }
}

fn model(k: [f32; 4]) -> VignetteModel {
    VignetteModel {
        k: [f64::from(k[0]), f64::from(k[1]), f64::from(k[2])],
    }
}

/// Ảnh phẳng 1.0 nhân V(r) biết trước (đúng công thức REQ-P10-07, r theo tâm/r_norm).
fn vignetted_flat(p: &VignetteParamsGpu) -> Vec<f32> {
    let m = model(p.k);
    let mut out = vec![0.0_f32; W * H];
    for y in 0..H {
        for x in 0..W {
            let dx = x as f64 - f64::from(p.center[0]);
            let dy = y as f64 - f64::from(p.center[1]);
            let r = (dx * dx + dy * dy).sqrt() / f64::from(p.r_norm);
            out[y * W + x] = m.eval(r) as f32;
        }
    }
    out
}

#[test]
fn v_zero_is_bit_identical() {
    let p = params(K, 0.0, 1);
    let src = vignetted_flat(&p);
    let mut buf = src.clone();
    apply_vignette_cfa(&mut buf, W, H, &p);
    assert_eq!(buf, src);
}

#[test]
fn disabled_is_bit_identical() {
    let p = params(K, 1.0, 0);
    let src = vignetted_flat(&p);
    let mut buf = src.clone();
    apply_vignette_cfa(&mut buf, W, H, &p);
    assert_eq!(buf, src);
}

#[test]
fn v_one_flattens_within_one_percent() {
    let p = params(K, 1.0, 1);
    let mut buf = vignetted_flat(&p);
    apply_vignette_cfa(&mut buf, W, H, &p);
    let worst = buf.iter().map(|v| (v - 1.0).abs()).fold(0.0_f32, f32::max);
    assert!(worst <= 0.01, "độ lệch {worst} > 1 %");
}

#[test]
fn v_two_gain_is_v_pow_minus_two() {
    let m = model(K);
    for &r in &[0.0, 0.3, 0.7, 1.1] {
        let expect = m.eval(r).max(0.125).powi(-2);
        let got = f64::from(vignette_gain(&m, r, 2.0));
        assert!((got - expect).abs() <= 1e-6, "r={r}: {got} vs {expect}");
    }
}

#[test]
fn gain_is_clamped_to_1_8_and_8() {
    // V(r) = 1 − 5 r² ⇒ âm ở r = 1: max(V, 0,125) = 0,125 ⇒ 0,125^(−2) = 64 → kẹp 8.
    let dark = VignetteModel {
        k: [-5.0, 0.0, 0.0],
    };
    assert_eq!(vignette_gain(&dark, 1.0, 2.0), 8.0);
    // V lớn ⇒ g^(−v) nhỏ → kẹp 1/8.
    let bright = VignetteModel {
        k: [15.0, 0.0, 0.0],
    };
    assert_eq!(vignette_gain(&bright, 1.0, 2.0), 0.125);
}

#[test]
fn vignette_wgsl_parses_and_validates() {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    const WGSL: &str = include_str!("../../literaw-gpu/shaders/geom/vignette.wgsl");
    let module = naga::front::wgsl::parse_str(WGSL).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");
}
