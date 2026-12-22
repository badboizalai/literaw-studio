//! SPEC-P08 T-P08-07 — TC-UNIT-PRF-005: `LookResolved::apply` (Amount, chuỗi, skin).
#![allow(clippy::unwrap_used, clippy::float_cmp)]
use std::sync::Arc;

use literaw_color::drt::DRT_V1;
use literaw_color::lut::{CubeFile, Lut1d, Lut3d, lerp1d, tetra};
use literaw_color::skin::protect_weight;
use literaw_core::nodes::look::LookResolved;
use literaw_core::nodes::look::encode::{Codec, InputSpace};

const SPACES: [InputSpace; 3] = [
    InputSpace::DisplaySrgb,
    InputSpace::DisplayRec709G24,
    InputSpace::SceneLogLiteraw,
];
/// Trung tính, da, bão hòa, HDR, ngoài gamut 709.
const PIXELS: [[f32; 3]; 6] = [
    [0.18, 0.18, 0.18],
    [0.35, 0.2, 0.13],
    [0.6, 0.1, 0.05],
    [4.0, 2.0, 1.0],
    [0.0, 0.5, 0.0],
    [0.9, 0.02, 0.4],
];

/// LUT 3D 2³ của hàm affine `f` (tetrahedral tái tạo chính xác).
fn lut3d(f: impl Fn([f32; 3]) -> [f32; 3]) -> Lut3d {
    let bit = |i: u32, c: u32| ((i >> c) & 1) as u8;
    Lut3d {
        size: 2,
        domain_min: [0.0; 3],
        domain_max: [1.0; 3],
        data: (0..8)
            .map(|i| f([0, 1, 2].map(|c| f32::from(bit(i, c)))))
            .collect(),
    }
}

fn cube(shaper: Option<Lut1d>, lut3d: Option<Lut3d>) -> Arc<CubeFile> {
    Arc::new(CubeFile {
        title: None,
        shaper,
        lut3d,
    })
}

/// Đảo kênh + nén, đầu ra nằm trong [0, 1].
fn swap() -> Arc<CubeFile> {
    cube(None, Some(lut3d(|[r, g, b]| [b, 0.8 * g + 0.1, r])))
}

/// Khử bão hòa về phía trong.
fn flat() -> Arc<CubeFile> {
    cube(
        None,
        Some(lut3d(|e| {
            e.map(|v| 0.6 * v + 0.4 * (e[0] + e[1] + e[2]) / 3.0)
        })),
    )
}

fn look(chain: &[(&Arc<CubeFile>, InputSpace)], amount: f32, skin_protect: f32) -> LookResolved {
    LookResolved {
        chain: chain.iter().map(|(c, s)| (Arc::clone(c), *s)).collect(),
        amount,
        skin_protect,
    }
}

#[track_caller]
fn close(a: [f32; 3], b: [f32; 3], tol: f32) {
    let scale = b.iter().fold(1.0f32, |m, v| m.max(v.abs()));
    for c in 0..3 {
        assert!((a[c] - b[c]).abs() <= tol * scale, "{a:?} != {b:?}");
    }
}

// TC-UNIT-PRF-005: amount 0 hoặc chuỗi rỗng ⇒ skipped, giữ nguyên bit
#[test]
fn identity_is_bit_exact() {
    let lut = swap();
    let off = look(&[(&lut, InputSpace::DisplaySrgb)], 0.0, 1.0);
    let empty = look(&[], 1.0, 0.0);
    for l in [off, empty] {
        assert!(l.is_identity());
        for x in PIXELS.into_iter().chain([[f32::NAN, -0.0, -1.0]]) {
            assert_eq!(
                l.apply(x, None).map(f32::to_bits),
                x.map(f32::to_bits),
                "{x:?}"
            );
        }
    }
    assert!(!look(&[(&lut, InputSpace::DisplaySrgb)], 0.01, 0.0).is_identity());
}

// TC-UNIT-PRF-005: 50/100/200 % trong không gian mã hóa; 200 % kẹp [0, 1]
#[test]
fn amount_in_encoded_space() {
    let codec = Codec::new(DRT_V1).unwrap();
    let lut = swap();
    for space in SPACES {
        for x in PIXELS {
            let (e, by) = codec.encode(space, x);
            let o = tetra(lut.lut3d.as_ref().unwrap(), e);
            for a in [0.5f32, 1.0, 2.0] {
                let mut want = [0, 1, 2].map(|c| e[c] + a * (o[c] - e[c]));
                if a > 1.0 {
                    want = want.map(|v| v.clamp(0.0, 1.0));
                }
                let got = look(&[(&lut, space)], a, 0.0).apply(x, None);
                close(got, codec.decode(space, want, by), 1e-6);
            }
        }
    }
}

// TC-UNIT-PRF-005: LUT 1D và shaper 1D → 3D
#[test]
fn shaper_runs_before_3d() {
    let codec = Codec::new(DRT_V1).unwrap();
    let shaper = Lut1d {
        size: 2,
        domain_min: [0.0; 3],
        domain_max: [1.0; 3],
        data: vec![[0.1; 3], [0.7; 3]],
    };
    let both = cube(Some(shaper.clone()), swap().lut3d.clone());
    let only1d = cube(Some(shaper.clone()), None);
    let space = InputSpace::DisplaySrgb;
    for x in PIXELS {
        let (e, by) = codec.encode(space, x);
        let s = lerp1d(&shaper, e);
        let want = tetra(both.lut3d.as_ref().unwrap(), s);
        close(
            look(&[(&both, space)], 1.0, 0.0).apply(x, None),
            codec.decode(space, want, by),
            1e-6,
        );
        close(
            look(&[(&only1d, space)], 1.0, 0.0).apply(x, None),
            codec.decode(space, s, by),
            1e-6,
        );
    }
}

// TC-UNIT-PRF-005: chuỗi film_sim → lut = áp tuần tự (± 1e-6)
#[test]
fn chain_equals_sequential() {
    let (film, user) = (flat(), swap());
    for s0 in SPACES {
        for s1 in SPACES {
            for x in PIXELS {
                let mid = look(&[(&film, s0)], 1.0, 0.0).apply(x, None);
                let want = look(&[(&user, s1)], 1.0, 0.0).apply(mid, None);
                let got = look(&[(&film, s0), (&user, s1)], 1.0, 0.0).apply(x, None);
                close(got, want, 1e-6);
            }
        }
    }
}

// TC-UNIT-PRF-005: Amount trên cả chuỗi, liên tục khi a → 0; chuỗi a = 0 ⇒ đầu vào
#[test]
fn chain_amount_is_continuous_at_zero() {
    let (film, user) = (flat(), swap());
    for s0 in SPACES {
        for s1 in SPACES {
            for x in PIXELS {
                let got = look(&[(&film, s0), (&user, s1)], 1e-6, 0.0).apply(x, None);
                close(got, x, 1e-3);
            }
        }
    }
}

// TC-UNIT-PRF-005: skin_protect kéo về đầu vào theo w(x), nhân mask; w = 0 giữ nguyên bit
#[test]
fn skin_protect_blends_toward_input() {
    let codec = Codec::new(DRT_V1).unwrap();
    let (lut, space) = (swap(), InputSpace::DisplaySrgb);
    let skin = PIXELS[1];
    let w = protect_weight(skin, None);
    assert!(w > 0.5, "{w}");
    let (e, by) = codec.encode(space, skin);
    let o = tetra(lut.lut3d.as_ref().unwrap(), e);
    let want = [0, 1, 2].map(|c| o[c] + (e[c] - o[c]) * 0.6 * w);
    let protected = look(&[(&lut, space)], 1.0, 0.6);
    close(
        protected.apply(skin, None),
        codec.decode(space, want, by),
        1e-6,
    );
    let plain = look(&[(&lut, space)], 1.0, 0.0);
    for (x, mask) in [(skin, Some(0.0)), (PIXELS[0], None)] {
        assert_eq!(protected.apply(x, mask), plain.apply(x, mask), "{x:?}");
    }
}

// TC-UNIT-PRF-005: REQ-P08-16 — NaN/±Inf coi = 0, đầu ra hữu hạn
#[test]
fn non_finite_input_gives_finite_output() {
    let lut = swap();
    for space in SPACES {
        let l = look(&[(&lut, space), (&lut, space)], 2.0, 1.0);
        let got = l.apply([f32::NAN, f32::INFINITY, f32::NEG_INFINITY], None);
        assert!(got.iter().all(|v| v.is_finite()), "{got:?}");
    }
}
