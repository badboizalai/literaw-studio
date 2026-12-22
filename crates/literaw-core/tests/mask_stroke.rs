//! SPEC-M01 T-M01-05 — nét cọ: dab theo cung, profile cos, flow/density/pressure/erase.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::many_single_char_names
)] // tests only
use literaw_core::geom::frames::Homography;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::feather::resample;
use literaw_core::mask::stroke::{CpuStrokes, Dab, StrokeRasterizer, dabs, dirty_rect};
use literaw_core::mask::stroke_codec::{QPoint, encode_quantized, encode_raster};
use literaw_core::ops::pyramid::Plane;
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::mask::{MaskError, PressureMap, RasterData, Stroke};

const TOL: f64 = 1.0 / 1024.0;

fn geom(src: (u32, u32), exif: u8, dist: Option<DistortionModel>) -> GeomMap {
    let (w, h) = (f64::from(src.0), f64::from(src.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    let Homography { h: hom, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size: src,
        out_size: src,
        out_scale: 1.0,
        lens: dist.map(|d| LensResolved {
            s_auto: s_auto(&d, 1.0, w, h, r_n),
            distortion: d,
            tca: TcaModel::None,
            vignette: None,
            r_norm_px: r_n,
            r_norm_vig_px: r_vig,
            s_dist: 1.0,
            v_vig: 0.0,
        }),
        orient: Orientation::from_exif(exif),
        h: hom,
        h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    }
}

fn region(level: u8, x: u32, y: u32, w: u32, h: u32) -> RenderRegion {
    RenderRegion { level, x, y, w, h }
}

/// Nét qua các điểm `[x, y, pressure]` (px L0 khung O), bán kính `r_px`.
fn stroke(o: [u32; 2], r_px: f32, pts: &[[f64; 3]]) -> Stroke {
    let q: Vec<QPoint> = pts
        .iter()
        .map(|p| QPoint {
            x: (p[0] / f64::from(o[0]) * 65535.0).round() as u16,
            y: (p[1] / f64::from(o[1]) * 65535.0).round() as u16,
            p: (p[2] * 255.0).round() as u8,
        })
        .collect();
    Stroke {
        r: r_px / o[0].max(o[1]) as f32,
        feather: 0.5,
        flow: 0.3,
        density: 1.0,
        erase: false,
        auto_mask: false,
        pressure: PressureMap::None,
        pts: encode_quantized(&q, true).expect("encode"),
    }
}

fn raster(strokes: &[Stroke], r: RenderRegion, map: &GeomMap) -> Vec<u16> {
    CpuStrokes::default()
        .rasterize(strokes, r, map, None)
        .expect("rasterize")
}

fn alpha(v: u16) -> f64 {
    f64::from(v) / 65535.0
}

/// Tham chiếu f64 độc lập: tích lũy trong nét tại điểm `p` (ℓ) theo REQ-M01-08.
fn reference(dabs: &[Dab], st: &Stroke, p: [f64; 2]) -> f64 {
    let f = f64::from(st.feather);
    let mut s = 0.0;
    for d in dabs {
        let rho = (p[0] - f64::from(d.c[0])).hypot(p[1] - f64::from(d.c[1])) / f64::from(d.r);
        let w = if rho <= 1.0 - f {
            1.0
        } else if rho <= 1.0 {
            0.5 * (1.0 + (std::f64::consts::PI * (rho - 1.0 + f) / f).cos())
        } else {
            0.0
        };
        s += f64::from(d.flow) * w * (1.0 - s);
    }
    s.min(f64::from(st.density))
}

// ---------- TC-UNIT-MASK-006 (AC-M01-06) ----------

const LINE: (u32, u32) = (1200, 400);

fn line() -> Stroke {
    stroke(
        [1200, 400],
        20.0,
        &[[100.0, 200.0, 1.0], [1100.0, 200.0, 1.0]],
    )
}

// TC-UNIT-MASK-006: dab cách đều theo cung, bước max(0,1·r_eff, 0,5 px L0)
#[test]
fn dabs_are_evenly_spaced() {
    for (r_px, step) in [(20.0f32, 2.0), (2.0, 0.5)] {
        let st = Stroke {
            r: r_px / 1200.0,
            ..line()
        };
        let d = dabs(&st, [1200, 400]).expect("dabs");
        let want = (1000.0 / step) as usize;
        assert!(d.len().abs_diff(want + 1) <= 1, "{} dab", d.len());
        for w in d.windows(2) {
            let gap = f64::from(w[1].c[0] - w[0].c[0]) * 1200.0;
            assert!((gap - step).abs() < 1e-3, "bước {gap}");
        }
    }
}

// TC-UNIT-MASK-006: α tâm nét = min(1 − (1 − flow)^n_eff, density) và profile ngang ± 1/1024
#[test]
fn centre_and_profile_match_formula() {
    let map = geom(LINE, 1, None);
    let r = region(0, 0, 0, LINE.0, LINE.1);
    for (flow, density) in [(0.3f32, 0.8f32), (0.02, 1.0), (0.3, 1.0)] {
        let st = Stroke {
            flow,
            density,
            ..line()
        };
        let a = raster(std::slice::from_ref(&st), r, &map);
        // Đường tâm y = 200 px nằm giữa hai hàng 199 và 200: ρ của dab thứ k cách (2k, 0,5) px.
        let (x, long) = (600usize, 1200.0);
        for y in 175..225usize {
            let p = [(x as f64 + 0.5) / long, (y as f64 + 0.5) / long];
            let (mut n_eff, f) = (0.0, f64::from(flow));
            for k in 0..=500 {
                let dx = p[0] * long - (100.0 + 2.0 * f64::from(k));
                let rho = dx.hypot(p[1] * long - 200.0) / 20.0;
                let w = if rho <= 0.5 {
                    1.0
                } else if rho <= 1.0 {
                    0.5 * (1.0 + (std::f64::consts::PI * (rho - 0.5) / 0.5).cos())
                } else {
                    0.0
                };
                n_eff += (1.0 - f * w).ln() / (1.0 - f).ln();
            }
            let want = (1.0 - (1.0 - f).powf(n_eff)).min(f64::from(density));
            let got = alpha(a[y * LINE.0 as usize + x]);
            // Toạ độ u16 lệch ≤ 0,01 px ⇒ thêm sai số của riêng vị trí lượng tử, không phải raster.
            let quant = reference(&dabs(&st, [1200, 400]).expect("dabs"), &st, p);
            assert!((got - quant).abs() <= TOL, "y={y} got={got} want={quant}");
            if y == 199 || y == 200 {
                assert!((got - want).abs() <= TOL, "tâm got={got} want={want}");
            }
        }
    }
}

// TC-UNIT-MASK-006: L2 so với L0 thu nhỏ |Δα| p99 ≤ 2/255
#[test]
fn level2_matches_downsampled_level0() {
    let src = (3000u32, 2000u32);
    let map = geom(src, 1, None);
    let st = Stroke {
        density: 0.8,
        ..stroke(
            [src.0, src.1],
            20.0,
            &[[1000.0, 900.0, 1.0], [2000.0, 900.0, 1.0]],
        )
    };
    let l0 = raster(std::slice::from_ref(&st), region(0, 0, 0, 3000, 2000), &map);
    let l2 = raster(std::slice::from_ref(&st), region(2, 0, 0, 750, 500), &map);
    let l0 = Plane::from_fn(3000, 2000, |x, y| alpha(l0[y * 3000 + x]) as f32);
    let down = resample(&l0, 0, 2, [0, 0, 750, 500]);
    let p99 = |keep: &dyn Fn(usize, usize) -> bool| {
        let mut d: Vec<f64> = (0..750 * 500)
            .filter(|i| keep(i % 750, i / 750))
            .map(|i| (alpha(l2[i]) - f64::from(down.at(i % 750, i / 750))).abs())
            .collect();
        d.sort_by(f64::total_cmp);
        d[(d.len() * 99).div_ceil(100) - 1]
    };
    let frame = p99(&|_, _| true);
    let bbox = p99(&|x, y| (245..505).contains(&x) && (220..230).contains(&y));
    eprintln!("L2 vs L0: p99 khung = {frame:.5}, p99 trong bbox nét = {bbox:.5}");
    assert!(frame <= 2.0 / 255.0, "p99 {frame}");
    // p99 toàn khung không thấy được mép nét (< 1 % pixel): kiểm thêm nét không dày lên hay lệch tâm.
    for rows in [220..225usize, 225..230] {
        let d: Vec<f64> = rows
            .flat_map(|y| (250..500usize).map(move |x| [x, y]))
            .map(|[x, y]| alpha(l2[y * 750 + x]) - f64::from(down.at(x, y)))
            .collect();
        let bias = d.iter().sum::<f64>() / d.len() as f64;
        assert!(bias.abs() <= 2.0 / 255.0, "lệch trung bình {bias}");
    }
}

// TC-UNIT-MASK-006: nét cong, xoay + méo ống kính: mọi pixel khớp công thức (cắt tile không mất dab)
#[test]
fn curved_stroke_matches_reference_through_geom_map() {
    let map = geom((300, 200), 6, Some(DistortionModel::Poly3 { k1: -0.04 }));
    let o = map.o_pixel_size();
    assert_eq!(o, [200, 300]);
    let st = Stroke {
        pressure: PressureMap::SizeFlow,
        ..stroke(
            o,
            24.0,
            &[
                [30.0, 40.0, 0.2],
                [150.0, 80.0, 1.0],
                [60.0, 170.0, 0.6],
                [170.0, 280.0, 0.9],
            ],
        )
    };
    let d = dabs(&st, o).expect("dabs");
    for level in 0..=2u8 {
        let (w, h) = (300 >> level, 200 >> level);
        let a = raster(std::slice::from_ref(&st), region(level, 0, 0, w, h), &map);
        assert!(a.iter().any(|&v| v > 30_000));
        for (i, &v) in a.iter().enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let u = map.s_to_o(level, [x as f32 + 0.5, y as f32 + 0.5]);
            let p = [0, 1].map(|k| f64::from(u[k]) * f64::from(o[k]) / 300.0);
            let want = reference(&d, &st, p);
            assert!((alpha(v) - want).abs() <= TOL, "L{level} ({x},{y})");
        }
    }
}

// TC-UNIT-MASK-006: Catmull-Rom đi qua mọi điểm; điểm trùng không sinh NaN; 1 điểm = 1 dab
#[test]
fn spline_passes_through_points() {
    let o = [1000, 1000];
    let pts = [
        [100.0, 100.0, 1.0],
        [100.0, 100.0, 1.0],
        [400.0, 700.0, 1.0],
        [420.0, 690.0, 1.0],
        [900.0, 200.0, 1.0],
        [900.0, 200.0, 1.0],
    ];
    let d = dabs(&stroke(o, 10.0, &pts), o).expect("dabs");
    assert!(d.iter().all(|d| d.c.iter().all(|c| c.is_finite())));
    for p in pts {
        let near = d
            .iter()
            .map(|d| (f64::from(d.c[0]) * 1e3 - p[0]).hypot(f64::from(d.c[1]) * 1e3 - p[1]))
            .fold(f64::INFINITY, f64::min);
        assert!(near <= 1.0, "{p:?} cách dab gần nhất {near} px");
    }
    assert_eq!(dabs(&stroke(o, 10.0, &pts[..1]), o).expect("tap").len(), 1);
    assert_eq!(dabs(&stroke(o, 10.0, &pts[..2]), o).expect("tap").len(), 1);
}

// TC-UNIT-MASK-006: áp lực đổi r_eff = r·lerp(0,2, 1, p) và flow·p đúng theo PressureMap
#[test]
fn pressure_maps_to_size_and_flow() {
    let o = [1000, 1000];
    for (map, r, flow) in [
        (PressureMap::None, 1.0, 1.0),
        (PressureMap::Size, 0.52, 1.0),
        (PressureMap::Flow, 1.0, 0.4),
        (PressureMap::SizeFlow, 0.52, 0.4),
    ] {
        let st = Stroke {
            pressure: map,
            ..stroke(o, 50.0, &[[500.0, 500.0, 0.4]])
        };
        let d = dabs(&st, o).expect("dabs")[0];
        assert!((d.r / st.r - r).abs() < 1e-6 && (d.flow / st.flow - flow).abs() < 1e-6);
    }
}

// ---------- TC-UNIT-MASK-007: gộp nét, thứ tự, tất định ----------

// TC-UNIT-MASK-007: nét erase sau nét add cho α = A·(1 − s); thứ tự nét có ý nghĩa
#[test]
fn erase_multiplies_and_order_matters() {
    let map = geom(LINE, 1, None);
    let r = region(0, 0, 0, LINE.0, LINE.1);
    let add = Stroke {
        density: 0.8,
        ..line()
    };
    let mut erase = stroke(
        [1200, 400],
        30.0,
        &[[600.0, 100.0, 1.0], [600.0, 300.0, 1.0]],
    );
    erase.density = 0.6;
    let s = raster(std::slice::from_ref(&erase), r, &map);
    erase.erase = true;
    let a = raster(std::slice::from_ref(&add), r, &map);
    let both = raster(&[add.clone(), erase.clone()], r, &map);
    for i in 0..a.len() {
        let want = alpha(a[i]) * (1.0 - alpha(s[i]));
        assert!((alpha(both[i]) - want).abs() <= 2.0 / 65535.0, "pixel {i}");
    }
    let mid = 200 * LINE.0 as usize + 600;
    assert!((alpha(both[mid]) - 0.32).abs() <= TOL);
    // Xóa trước khi có gì để xóa ⇒ không tác dụng.
    assert_eq!(raster(&[erase, add], r, &map), a);
}

// TC-UNIT-MASK-007: hai nét add gộp A + s(1 − A), density chỉ là trần trong một nét
#[test]
fn add_accumulates_across_strokes() {
    let map = geom(LINE, 1, None);
    let st = Stroke {
        density: 0.5,
        ..line()
    };
    let a = raster(&[st.clone(), st], region(0, 0, 0, LINE.0, LINE.1), &map);
    let mid = 200 * LINE.0 as usize + 600;
    assert!((alpha(a[mid]) - 0.75).abs() <= TOL);
}

// TC-UNIT-MASK-007: bit-identical giữa hai lần chạy, qua serde, và ROI = cắt từ toàn khung
#[test]
fn deterministic_across_runs_serde_and_roi() {
    let map = geom((300, 200), 6, Some(DistortionModel::Poly3 { k1: -0.04 }));
    let o = map.o_pixel_size();
    let mut strokes = vec![
        stroke(
            o,
            17.3,
            &[[20.0, 30.0, 0.3], [180.0, 150.0, 1.0], [40.0, 260.0, 0.7]],
        ),
        stroke(o, 9.1, &[[100.0, 20.0, 1.0], [100.0, 280.0, 0.5]]),
    ];
    strokes[1].erase = true;
    let full = raster(&strokes, region(0, 0, 0, 300, 200), &map);
    assert_eq!(full, raster(&strokes, region(0, 0, 0, 300, 200), &map));
    let json = serde_json::to_string(&strokes).expect("json");
    let back: Vec<Stroke> = serde_json::from_str(&json).expect("strokes");
    assert_eq!(full, raster(&back, region(0, 0, 0, 300, 200), &map));
    let roi = raster(&strokes, region(0, 37, 21, 101, 77), &map);
    for (i, &v) in roi.iter().enumerate() {
        assert_eq!(v, full[(i / 101 + 21) * 300 + i % 101 + 37]);
    }
}

// TC-UNIT-MASK-007: thành phần đã Gộp nét bắt đầu từ A₀ = raster (REQ-M01-18)
#[test]
fn starts_from_merged_raster() {
    let map = geom(LINE, 1, None);
    let r = region(0, 0, 0, LINE.0, LINE.1);
    let r8: Vec<u8> = (0..300 * 100)
        .map(|i| if i % 300 < 150 { 128 } else { 0 })
        .collect();
    let data = RasterData {
        w: 300,
        h: 100,
        fmt: "r8".into(),
        data: encode_raster(300, 100, &r8).expect("raster"),
    };
    let base = CpuStrokes { base: Some(&data) };
    let mut st = line();
    st.density = 0.5;
    let run = |s: &[Stroke]| base.rasterize(s, r, &map, None).expect("rasterize");
    let a0 = 128.0 / 255.0;
    let at = |a: &[u16], x: usize, y: usize| alpha(a[y * LINE.0 as usize + x]);
    let none = run(&[]);
    assert!((at(&none, 300, 50) - a0).abs() <= 1.0 / 65535.0);
    assert_eq!(at(&none, 900, 50), 0.0);
    let add = run(std::slice::from_ref(&st));
    assert!((at(&add, 300, 200) - (a0 + 0.5 * (1.0 - a0))).abs() <= TOL);
    assert!((at(&add, 900, 200) - 0.5).abs() <= TOL);
    st.erase = true;
    let cut = run(&[st]);
    assert!((at(&cut, 300, 200) - a0 * 0.5).abs() <= TOL);
}

// TC-UNIT-MASK-007: ngoài dirty rect của các dab mới raster không đổi; rect ôm sát dab
#[test]
fn dirty_rect_bounds_the_change() {
    let map = geom((300, 200), 6, Some(DistortionModel::Poly3 { k1: -0.04 }));
    let o = map.o_pixel_size();
    let full = region(0, 0, 0, 300, 200);
    let old = stroke(o, 20.0, &[[20.0, 30.0, 1.0], [180.0, 250.0, 1.0]]);
    let new = stroke(o, 12.0, &[[90.0, 140.0, 1.0], [110.0, 150.0, 1.0]]);
    let before = raster(std::slice::from_ref(&old), full, &map);
    let after = raster(&[old, new.clone()], full, &map);
    let d = dabs(&new, o).expect("dabs");
    let r = dirty_rect(&d, full, &map).expect("dirty");
    for i in 0..before.len() {
        let (x, y) = (i as u32 % 300, i as u32 / 300);
        if !(r.x..r.x + r.w).contains(&x) || !(r.y..r.y + r.h).contains(&y) {
            assert_eq!(before[i], after[i], "({x},{y})");
        }
    }
    // Khung S xoay 90° so với O: bbox dab 44×34 px (O) → 34×44 px (S), méo làm giãn vài %.
    assert!(r.w <= 38 && r.h <= 48, "{r:?}");
    let far = Dab {
        c: [5.0, 5.0],
        ..d[0]
    };
    assert!(dirty_rect(&[far], full, &map).is_none());
}

// TC-UNIT-MASK-007: payload hỏng, quá nhiều dab, auto_mask chưa có guide ⇒ lỗi, không panic
#[test]
fn bad_strokes_are_rejected() {
    let map = geom(LINE, 1, None);
    let run =
        |st: Stroke| CpuStrokes::default().rasterize(&[st], region(0, 0, 0, 64, 64), &map, None);
    let mut st = line();
    st.pts = "lrs1:!!".into();
    assert!(matches!(run(st), Err(MaskError::StrokeDecode(_))));
    let mut st = line();
    st.auto_mask = true;
    assert!(matches!(run(st), Err(MaskError::InvalidArg { .. })));
    let zigzag: Vec<[f64; 3]> = (0..4096)
        .map(|i| [f64::from(i % 2) * 9000.0, f64::from(i), 1.0])
        .collect();
    let huge = stroke([9000, 6000], 1.0, &zigzag);
    assert!(matches!(
        dabs(&huge, [9000, 6000]),
        Err(MaskError::InvalidArg { max: Some(_), .. })
    ));
}
