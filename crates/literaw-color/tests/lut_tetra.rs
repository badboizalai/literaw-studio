//! SPEC-P08 T-P08-04: tetrahedral, 1D và resample (REQ-P08-04, -05; AC-P08-03, phần CPU).
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use literaw_color::lut::{Lut1d, Lut3d, lerp1d, resample, tetra};
use proptest::prelude::*;

fn lut3d(n: u32, lo: [f32; 3], hi: [f32; 3], f: impl Fn([f32; 3]) -> [f32; 3]) -> Lut3d {
    let at = |k: u32, c: usize| lo[c] + (hi[c] - lo[c]) * (k as f32 / (n - 1) as f32);
    let mut data = Vec::new();
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                data.push(f([at(r, 0), at(g, 1), at(b, 2)]));
            }
        }
    }
    Lut3d {
        size: n,
        domain_min: lo,
        domain_max: hi,
        data,
    }
}

/// Lưới điểm giả ngẫu nhiên tất định trong `[0, 1]³` (dãy R3).
fn points(count: u32) -> impl Iterator<Item = [f32; 3]> {
    (1..=count).map(|k| {
        [0.819_172_5_f64, 0.671_043_6, 0.549_700_5].map(|a| (f64::from(k) * a).fract() as f32)
    })
}

fn assert_close(a: [f32; 3], b: [f32; 3], tol: f32) {
    for c in 0..3 {
        assert!((a[c] - b[c]).abs() <= tol, "{a:?} != {b:?} (tol {tol})");
    }
}

// TC-UNIT-PRESET-018
#[test]
fn identity_lut_returns_input() {
    for n in [2, 17, 33, 65, 129] {
        let l = lut3d(n, [0.0; 3], [1.0; 3], |e| e);
        for e in points(100_000).chain([[0.0; 3], [1.0; 3], [0.5; 3]]) {
            assert_close(tetra(&l, e), e, 1e-6);
        }
    }
}

// TC-UNIT-PRESET-018
#[test]
fn input_outside_domain_is_clamped() {
    let l = lut3d(17, [-0.5; 3], [1.5; 3], |e| e);
    assert_close(tetra(&l, [-9.0, 9.0, 0.25]), [-0.5, 1.5, 0.25], 1e-6);
}

// TC-UNIT-PRESET-018
#[test]
fn lerp1d_is_per_channel_over_its_domain() {
    let l = Lut1d {
        size: 3,
        domain_min: [0.0, -1.0, 0.0],
        domain_max: [1.0, 1.0, 2.0],
        data: vec![[0.0, 10.0, 0.0], [1.0, 20.0, 0.0], [4.0, 40.0, 8.0]],
    };
    assert_close(lerp1d(&l, [0.25, 0.5, 1.5]), [0.5, 30.0, 4.0], 1e-6);
    assert_close(lerp1d(&l, [-3.0, 3.0, 2.0]), [0.0, 40.0, 8.0], 1e-6);
}

/// Oracle độc lập: đi từ c000 tới c111 theo thứ tự phần lẻ giảm dần (sort ổn định ⇒ phá hòa r>g>b).
fn reference(l: &Lut3d, e: [f32; 3]) -> [f32; 3] {
    let n = l.size as usize;
    let p = e.map(|v| v.clamp(0.0, 1.0) * (n - 1) as f32);
    let i = p.map(|v| (v as usize).min(n - 2));
    let f = [0, 1, 2].map(|c| p[c] - i[c] as f32);
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| f[b].total_cmp(&f[a]));
    let mut idx = i[0] + i[1] * n + i[2] * n * n;
    let mut out = l.data[idx];
    for axis in order {
        let next = idx + n.pow(axis as u32);
        for (c, o) in out.iter_mut().enumerate() {
            *o += f[axis] * (l.data[next][c] - l.data[idx][c]);
        }
        idx = next;
    }
    out
}

fn coeffs() -> impl Strategy<Value = ([[f32; 3]; 3], [f32; 3])> {
    (
        prop::array::uniform3(prop::array::uniform3(-1.0f32..1.0)),
        prop::array::uniform3(-0.5f32..0.5),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    // TC-UNIT-PRF-003
    #[test]
    fn affine_functions_are_exact(
        (m, o) in coeffs(),
        n in prop::sample::select(vec![2u32, 17, 33]),
    ) {
        let f = |e: [f32; 3]| {
            [0, 1, 2].map(|c| m[c][0] * e[0] + m[c][1] * e[1] + m[c][2] * e[2] + o[c])
        };
        let l = lut3d(n, [0.0; 3], [1.0; 3], f);
        for e in points(2_000) {
            assert_close(tetra(&l, e), f(e), 1e-6);
        }
    }

    // TC-UNIT-PRF-003
    #[test]
    fn random_luts_match_reference(
        data in prop::collection::vec(prop::array::uniform3(0.0f32..1.0), 27),
        // Bội của 1/8 ⇒ hay gặp phần lẻ bằng nhau (phá hòa).
        ties in prop::array::uniform3(0u8..=8),
    ) {
        let l = Lut3d { size: 3, domain_min: [0.0; 3], domain_max: [1.0; 3], data };
        for e in points(500).chain([ties.map(|v| f32::from(v) / 8.0)]) {
            assert_close(tetra(&l, e), reference(&l, e), 1e-6);
        }
    }
}

// TC-UNIT-PRF-003
#[test]
fn resample_129_to_65_stays_close() {
    let smooth = |e: [f32; 3]| {
        [
            e[0] * e[0] * (3.0 - 2.0 * e[0]),
            0.8 * e[1] + 0.2 * e[0] * e[2],
            (e[2] * 1.5).sin(),
        ]
    };
    let big = lut3d(129, [-0.25; 3], [1.25; 3], smooth);
    let small = resample(&big, 65);
    assert_eq!(small.size, 65);
    assert_eq!(small.data.len(), 65 * 65 * 65);
    assert_eq!(
        (small.domain_min, small.domain_max),
        ([-0.25; 3], [1.25; 3])
    );
    for e in points(100_000) {
        assert_close(tetra(&small, e), tetra(&big, e), 1e-3);
    }
}
