//! SPEC-P08 T-P08-06 — TC-UNIT-PRF-004: encode/decode `input_space` đồng nhất.
#![allow(clippy::unwrap_used, clippy::cast_precision_loss, clippy::float_cmp)]
use literaw_color::drt::DRT_V1;
use literaw_core::nodes::look::encode::{Codec, InputSpace};

const SPACES: [InputSpace; 3] = [
    InputSpace::DisplaySrgb,
    InputSpace::DisplayRec709G24,
    InputSpace::SceneLogLiteraw,
];

fn axis() -> Vec<f32> {
    let log = (0..31).map(|i| (-16.0 + i as f32 * 32.0 / 30.0).exp2());
    [-0.0625, 0.0].into_iter().chain(log).collect()
}

fn rel_err(a: [f32; 3], x: [f32; 3]) -> f32 {
    let scale = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let err = (0..3).fold(0.0f32, |m, i| m.max((a[i] - x[i]).abs()));
    if scale == 0.0 { err } else { err / scale }
}

// TC-UNIT-PRF-004: LUT đồng nhất ⇒ x' = x (≤ 1e-4 tương đối) trên lưới 33³
#[test]
fn identity_grid_33_cubed() {
    let c = Codec::new(DRT_V1).unwrap();
    let a = axis();
    for space in SPACES {
        let mut worst = (0.0f32, [0.0; 3]);
        for &r in &a {
            for &g in &a {
                for &b in &a {
                    let x = [r, g, b];
                    let (e, by) = c.encode(space, x);
                    assert!(
                        e.iter().all(|v| (0.0..=1.0).contains(v)),
                        "{space:?} {x:?} {e:?}"
                    );
                    let err = rel_err(c.decode(space, e, by), x);
                    if err > worst.0 {
                        worst = (err, x);
                    }
                }
            }
        }
        assert!(worst.0 <= 1e-4, "{space:?} worst {worst:?}");
    }
}

// TC-UNIT-PRF-004: laser Rec.2020 (ngoài gamut 709) vẫn đồng nhất
#[test]
fn identity_rec2020_lasers() {
    let c = Codec::new(DRT_V1).unwrap();
    for space in SPACES {
        for x in [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 4.0, 0.0],
            [0.2, 0.0, 0.0],
        ] {
            let (e, by) = c.encode(space, x);
            assert!(
                rel_err(c.decode(space, e, by), x) <= 1e-4,
                "{space:?} {x:?}"
            );
        }
    }
}

// TC-UNIT-PRF-004: LUT đảo R↔B — xám bất biến, hai lần đảo = đồng nhất, màu thật sự đổi
#[test]
fn swap_rb_lut() {
    let c = Codec::new(DRT_V1).unwrap();
    let swap = |e: [f32; 3]| [e[2], e[1], e[0]];
    for space in SPACES {
        let grey = [0.18; 3];
        let (e, by) = c.encode(space, grey);
        assert!(rel_err(c.decode(space, swap(e), by), grey) <= 1e-4);
        let x = [0.4, 0.2, 0.05];
        let (e, by) = c.encode(space, x);
        let y = c.decode(space, swap(e), by);
        assert!(rel_err(y, x) > 0.1, "{space:?} {y:?}");
        let (e2, by2) = c.encode(space, y);
        assert!(rel_err(c.decode(space, swap(e2), by2), x) <= 1e-3);
    }
}

// TC-UNIT-PRF-004: NaN/Inf → 0, kết quả hữu hạn
#[test]
fn non_finite_is_zero() {
    let c = Codec::new(DRT_V1).unwrap();
    for space in SPACES {
        let (e, by) = c.encode(space, [f32::NAN, f32::INFINITY, f32::NEG_INFINITY]);
        let (e0, _) = c.encode(space, [0.0; 3]);
        assert_eq!(e, e0);
        assert!(
            c.decode(space, [f32::NAN; 3], by)
                .iter()
                .all(|v| v.is_finite())
        );
    }
}
