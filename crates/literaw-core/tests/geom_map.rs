//! SPEC-P10 `GeomMap` V↔S, oriented↔S, `source_bbox` (TC-UNIT-GEO-004, AC-P10-09).
#![allow(clippy::many_single_char_names)] // tọa độ ngắn có chủ đích
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // tọa độ pixel nhỏ, không âm

use std::time::{Duration, Instant};

use literaw_core::geom::frames::{Homography, perspective_homography};
use literaw_core::geom::{CropRect, GeomConsts, GeomMap, Orientation};
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::Perspective;

const SRC: (u32, u32) = (600, 400);

/// xorshift64* tất định (NFR-034).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn lens(distortion: DistortionModel, tca: TcaModel, s_dist: f64) -> LensResolved {
    let (w, h) = (f64::from(SRC.0), f64::from(SRC.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    LensResolved {
        s_auto: s_auto(&distortion, s_dist, w, h, r_n),
        distortion,
        tca,
        vignette: None,
        r_norm_px: r_n,
        r_norm_vig_px: r_vig,
        s_dist,
        v_vig: 0.0,
    }
}

fn map(lens: Option<LensResolved>, exif: u8, persp: (i16, i16), angle: f64, scale: f64) -> GeomMap {
    let orient = Orientation::from_exif(exif);
    let o_size = if orient.swaps_axes() {
        (SRC.1, SRC.0)
    } else {
        SRC
    };
    let p = Perspective {
        v: persp.0,
        h: persp.1,
        rotate: 0.0,
        scale: 100,
    };
    let Homography { h, h_inv } = perspective_homography(&p, o_size, None, true);
    let crop = CropRect {
        x: 0.1,
        y: 0.15,
        w: 0.8,
        h: 0.7,
        angle_deg: angle,
    };
    let px = |n: u32, f: f64| ((f64::from(n) * f * scale).round() as u32).max(1);
    GeomMap {
        src_size: SRC,
        out_size: (px(o_size.0, crop.w), px(o_size.1, crop.h)),
        out_scale: scale,
        lens,
        orient,
        h,
        h_inv,
        crop,
    }
}

/// 50 cấu hình: 8 hướng × méo/TCA/phối cảnh/θ/out_scale khác nhau.
fn configs() -> Vec<GeomMap> {
    use DistortionModel as D;
    let dist = [
        D::None,
        D::Ptlens {
            a: 0.01,
            b: -0.03,
            c: 0.02,
        },
        D::Poly3 { k1: -0.04 },
        D::Poly3 { k1: 0.03 },
        D::Poly5 {
            k1: -0.05,
            k2: 0.01,
        },
    ];
    let tca = [
        TcaModel::None,
        TcaModel::Linear {
            k_r: 1.0004,
            k_b: 0.9996,
        },
        TcaModel::Poly3 {
            r: [0.0, 0.0002, 1.0003],
            b: [0.0001, 0.0, 0.9997],
        },
    ];
    (0..50)
        .map(|i| {
            let l = (i % 5 != 0).then(|| {
                lens(
                    dist[i % 5].clone(),
                    tca[i % 3].clone(),
                    [1.0, 0.5, 2.0][i % 3],
                )
            });
            let persp = [(0, 0), (10, -8), (-15, 5)][i % 3];
            let angle = [0.0, 3.5, -12.0, 30.0][i % 4];
            let scale = [1.0, 0.5, 0.25, 1.7][(i / 3) % 4];
            map(l, (i % 8) as u8 + 1, persp, angle, scale)
        })
        .collect()
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// TC-UNIT-GEO-004
#[test]
fn tc_unit_geo_004_identity_map_is_identity() {
    let mut m = map(None, 1, (0, 0), 0.0, 1.0);
    m.crop = CropRect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
        angle_deg: 0.0,
    };
    m.out_size = SRC;
    for p in [[0.5, 0.5], [123.25, 77.0], [599.5, 399.5]] {
        let s = m.view_to_source(p).expect("valid");
        assert!(dist(s, p) < 1e-9, "{s:?} vs {p:?}");
        let v = m.source_to_view(p).expect("valid");
        assert!(dist(v, p) < 1e-9);
    }
    assert!(
        m.view_to_source([-5.0, 10.0]).is_none(),
        "ngoài S ⇒ không hợp lệ"
    );
    assert!((m.local_scale([300.0, 200.0]) - 1.0).abs() < 1e-9);
}

// TC-UNIT-GEO-004
#[test]
fn tc_unit_geo_004_round_trip_below_0_01_px() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for (k, m) in configs().iter().enumerate() {
        let (ow, oh) = (f64::from(m.out_size.0), f64::from(m.out_size.1));
        let (sw, sh) = (f64::from(SRC.0), f64::from(SRC.1));
        let (mut n_v, mut n_s) = (0, 0);
        for _ in 0..10_000 {
            let v = [rng.next() * ow, rng.next() * oh];
            if let Some(s) = m.view_to_source(v) {
                let back = m.source_to_view(s).expect("S→V của điểm hợp lệ");
                assert!(dist(back, v) < 0.01, "cfg {k}: V→S→V {v:?} → {back:?}");
                n_v += 1;
            }
            let s = [rng.next() * sw, rng.next() * sh];
            if let Some(v) = m.source_to_view(s) {
                let back = m.view_to_source(v).expect("V→S của điểm hợp lệ");
                assert!(dist(back, s) < 0.01, "cfg {k}: S→V→S {s:?} → {back:?}");
                n_s += 1;
            }
        }
        assert!(
            n_v > 5_000 && n_s > 3_000,
            "cfg {k}: quá ít điểm hợp lệ ({n_v}, {n_s})"
        );
    }
}

// TC-UNIT-GEO-004: TCA — kênh G là tham chiếu, R/B lệch đúng theo mô hình.
#[test]
fn tc_unit_geo_004_rgb_uses_green_as_reference() {
    let l = lens(
        DistortionModel::None,
        TcaModel::Linear {
            k_r: 1.001,
            k_b: 0.999,
        },
        1.0,
    );
    let m = map(Some(l), 1, (0, 0), 0.0, 1.0);
    let v = [10.0, 20.0];
    let [r, g, b] = m.view_to_source_rgb(v).expect("valid");
    assert_eq!(Some(g), m.view_to_source(v));
    let c = [300.0, 200.0];
    for (p, k) in [(r, 1.001), (b, 0.999)] {
        assert!((p[0] - (c[0] + (g[0] - c[0]) * k)).abs() < 1e-9);
        assert!((p[1] - (c[1] + (g[1] - c[1]) * k)).abs() < 1e-9);
    }
}

// TC-UNIT-GEO-004: khung O chuẩn hóa ↔ S (mask/AI, M01/M03).
#[test]
fn tc_unit_geo_004_oriented_frame() {
    // EXIF 6 (quay 90° CW): góc trên-trái của O là góc dưới-trái của S.
    let m = map(None, 6, (10, 0), 5.0, 0.5);
    let s = m.oriented_to_source([0.0, 0.0]).expect("valid");
    assert!(dist(s, [0.0, 400.0]) < 1e-9, "{s:?}");
    let s = m.oriented_to_source([1.0, 0.0]).expect("valid");
    assert!(dist(s, [0.0, 0.0]) < 1e-9, "{s:?}");
    let mut rng = Rng(7);
    for m in configs() {
        for _ in 0..1_000 {
            let o = [rng.next(), rng.next()];
            if let Some(s) = m.oriented_to_source(o) {
                let back = m.source_to_oriented(s).expect("valid");
                let (wo, ho) = if m.orient.swaps_axes() {
                    (400.0, 600.0)
                } else {
                    (600.0, 400.0)
                };
                assert!(((back[0] - o[0]) * wo).hypot((back[1] - o[1]) * ho) < 0.01);
            }
        }
    }
}

/// Bộ đọc tham chiếu: Lanczos-3 bán kính `3·max(1, σ_max)` (≤ 12 px) quanh mỗi điểm lấy mẫu
/// (3 kênh), kẹp biên — ghi vết mọi pixel S thực sự đọc.
fn traced_reads(m: &GeomMap, rect: [u32; 4], halo: u32) -> Option<[i64; 4]> {
    let (w, h) = (i64::from(SRC.0), i64::from(SRC.1));
    let (x0, y0) = (
        i64::from(rect[0]) - i64::from(halo),
        i64::from(rect[1]) - i64::from(halo),
    );
    let (x1, y1) = (
        i64::from(rect[0] + rect[2] + halo),
        i64::from(rect[1] + rect[3] + halo),
    );
    let mut b = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for y in y0..y1 {
        for x in x0..x1 {
            let v = [x as f64 + 0.5, y as f64 + 0.5];
            let pts = m.view_to_source_rgb(v)?;
            let e = 0.5;
            let a = m.view_to_source([v[0] - e, v[1]])?;
            let bx = m.view_to_source([v[0] + e, v[1]])?;
            let c = m.view_to_source([v[0], v[1] - e])?;
            let d = m.view_to_source([v[0], v[1] + e])?;
            let sx = dist(a, bx);
            let sy = dist(c, d);
            let r = (3.0 * sx.max(sy).max(1.0)).min(12.0);
            for p in pts {
                let lo = |q: f64, n: i64| ((q - r - 0.5).ceil() as i64).clamp(0, n - 1);
                let hi = |q: f64, n: i64| ((q + r - 0.5).floor() as i64).clamp(0, n - 1);
                b[0] = b[0].min(lo(p[0], w));
                b[1] = b[1].min(lo(p[1], h));
                b[2] = b[2].max(hi(p[0], w));
                b[3] = b[3].max(hi(p[1], h));
            }
        }
    }
    Some(b)
}

// TC-UNIT-GEO-004: bbox chứa mọi pixel đọc và ≤ 1,2 × bao tối thiểu.
#[test]
fn tc_unit_geo_004_source_bbox_contains_traced_reads() {
    let mut checked = 0;
    for (k, m) in configs().iter().enumerate().step_by(5) {
        let (ow, oh) = m.out_size;
        for rect in [
            [0, 0, 64.min(ow), 64.min(oh)],
            [ow / 3, oh / 3, ow / 3, oh / 3],
        ] {
            let halo = 8;
            let Some(t) = traced_reads(m, rect, halo) else {
                continue;
            };
            let [bx, by, bw, bh] = m.source_bbox(rect, halo);
            assert!(
                bx <= t[0] && by <= t[1] && bx + bw > t[2] && by + bh > t[3],
                "cfg {k} rect {rect:?}: bbox {:?} không chứa vết {t:?}",
                [bx, by, bw, bh]
            );
            let min_area = ((t[2] - t[0] + 1) * (t[3] - t[1] + 1)) as f64;
            assert!(
                (bw * bh) as f64 <= 1.2 * min_area,
                "cfg {k} rect {rect:?}: bbox {bw}×{bh} > 1,2 × {min_area}"
            );
            checked += 1;
        }
    }
    assert!(checked >= 15, "quá ít ca kiểm ({checked})");
}

// TC-UNIT-GEO-004: vùng ra ngoài chân trời/ngoài S ⇒ bbox kẹp trong ảnh nguồn.
#[test]
fn tc_unit_geo_004_source_bbox_clamped_to_source() {
    let m = map(None, 1, (0, 0), 30.0, 1.0);
    let b = m.source_bbox([0, 0, m.out_size.0, m.out_size.1], 32);
    assert_eq!(b, [0, 0, 600, 400]);
}

// TC-UNIT-GEO-004: 1 000 điểm mỗi chiều ≤ 1 ms.
#[test]
fn tc_unit_geo_004_thousand_points_within_1ms() {
    let m = &configs()[13];
    let mut rng = Rng(42);
    let pts: Vec<[f64; 2]> = (0..1_000)
        .map(|_| [rng.next() * 400.0, rng.next() * 300.0])
        .collect();
    let best = |f: &dyn Fn([f64; 2]) -> Option<[f64; 2]>| {
        (0..20)
            .map(|_| {
                let t = Instant::now();
                let n = pts.iter().filter_map(|&p| f(p)).count();
                std::hint::black_box(n);
                t.elapsed()
            })
            .min()
            .unwrap_or(Duration::MAX)
    };
    let v2s = best(&|p| m.view_to_source(p));
    let s2v = best(&|p| m.source_to_view(p));
    // The 1 ms budget is for optimised builds; CI runs tests unoptimised, so allow 10x there.
    let budget = Duration::from_millis(if cfg!(debug_assertions) { 10 } else { 1 });
    assert!(v2s <= budget, "V→S {v2s:?}");
    assert!(s2v <= budget, "S→V {s2v:?}");
    assert_eq!(GeomConsts::NEWTON_MAX_ITERS, 8);
}
