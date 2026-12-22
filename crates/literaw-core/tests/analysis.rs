//! SPEC-M03 T-M03-04 — ảnh phân tích A01 và `AnalysisSource` trên pyramid (TC-UNIT-FACE-001).
#![allow(clippy::unwrap_used)]
#![allow(clippy::many_single_char_names)] // tọa độ ngắn có chủ đích
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // tọa độ pixel nhỏ, không âm

use std::f64::consts::TAU;

use literaw_ai::face::{Affine2, AnalysisImage, AnalysisSource, FaceError};
use literaw_color::measure::{image_stats, xyz_to_lab};
use literaw_color::primaries::{D65_XY, SRGB, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::analysis::PyramidSource;
use literaw_core::geom::frames::{Homography, perspective_homography};
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::DevelopParams;
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use tokio_util::sync::CancellationToken;

const HASH: &str = "b3:aa";

fn image(w: u32, h: u32, f: impl Fn(f64, f64) -> [f64; 3]) -> LinearImage {
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| (f64::from(x) + 0.5, f64::from(y) + 0.5)))
        .map(|(x, y)| {
            let [r, g, b] = f(x, y).map(|c| c as f32);
            [r, g, b, 1.0]
        })
        .collect();
    LinearImage { w, h, data }
}

fn pyramid(l0: &LinearImage) -> PreviewPyramid {
    let mut p = PreviewPyramid::new(l0.w, l0.h);
    p.build_from(0, l0).unwrap();
    p
}

fn geom(src: (u32, u32), exif: u8, lens: Option<LensResolved>) -> GeomMap {
    let Homography { h, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size: src,
        out_size: src,
        out_scale: 1.0,
        lens,
        orient: Orientation::from_exif(exif),
        h,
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

fn barrel((w, h): (u32, u32)) -> LensResolved {
    let (w, h) = (f64::from(w), f64::from(h));
    let distortion = DistortionModel::Poly3 { k1: -0.06 };
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    LensResolved {
        s_auto: s_auto(&distortion, 1.0, w, h, r_n),
        distortion,
        tca: TcaModel::None,
        vignette: None,
        r_norm_px: r_n,
        r_norm_vig_px: r_vig,
        s_dist: 1.0,
        v_vig: 0.0,
    }
}

fn analyze(l0: &LinearImage, map: &GeomMap) -> AnalysisImage {
    let p = pyramid(l0);
    let src = PyramidSource::new(&p, Some(l0), map, HASH, [0; 32]).unwrap();
    src.analysis_image(2048, &CancellationToken::new()).unwrap()
}

/// Cảnh trơn tần số thấp (linear Rec.2020), giá trị trong sRGB và dưới vai nén 0,9.
fn scene(x: f64, y: f64) -> [f64; 3] {
    [
        0.20 + 0.05 * (TAU * x / 900.0).sin(),
        0.18 + 0.04 * (TAU * y / 700.0).cos(),
        0.16 + 0.03 * (TAU * (x + y) / 1100.0).sin(),
    ]
}

/// Tham chiếu độc lập (f64) cho màu dưới vai nén: ma trận Rec.2020 → sRGB của ITU-R BT.2087,
/// OETF, lượng tử u8 — A01 là sRGB8 nên tham chiếu cũng ở sRGB8.
fn reference(rgb: [f64; 3], gain: f64) -> [u8; 3] {
    const M: [[f64; 3]; 3] = [
        [1.660_491, -0.587_641, -0.072_850],
        [-0.124_550, 1.132_900, -0.008_349],
        [-0.018_151, -0.100_579, 1.118_730],
    ];
    M.map(|r| {
        let linear: f64 = (0..3).map(|k| r[k] * rgb[k] * gain).sum();
        (Transfer::Srgb.encode(linear) * 255.0).round() as u8
    })
}

fn lab(px: &[u8]) -> [f64; 3] {
    let linear = [0, 1, 2].map(|c| Transfer::Srgb.decode(f64::from(px[c]) / 255.0));
    let xyz = mat_vec(&SRGB.rgb_to_xyz().unwrap(), linear);
    xyz_to_lab(xyz, D65_XY.to_xyz().unwrap())
}

/// `GeomMap` như executor sẽ dựng từ `DevelopParams` (ảnh EXIF 1, không profile ống kính).
fn geom_of(params: &DevelopParams, src: (u32, u32)) -> GeomMap {
    let g = &params.geometry;
    let mut orient = Orientation::rotate_cw((g.rotate / 90) as u8);
    if g.flip_h {
        orient = Orientation::flip_h().compose(orient);
    }
    let o_size = if orient.swaps_axes() {
        (src.1, src.0)
    } else {
        src
    };
    let Homography { h, h_inv } = perspective_homography(&g.perspective, o_size, None, true);
    let [x, y, w, height, angle_deg] =
        [g.crop.x, g.crop.y, g.crop.w, g.crop.h, g.crop.angle].map(f64::from);
    GeomMap {
        orient,
        h,
        h_inv,
        crop: CropRect {
            x,
            y,
            w,
            h: height,
            angle_deg,
        },
        ..geom(src, 1, None)
    }
}

// TC-UNIT-FACE-001: đổi DevelopParams sáng tạo, phối cảnh, crop ⇒ ctx hash và ảnh giữ nguyên;
// xoay/lật ⇒ ctx hash đổi
#[test]
fn develop_params_do_not_change_analysis() {
    let l0 = image(300, 200, scene);
    let run = |params: &DevelopParams| analyze(&l0, &geom_of(params, (300, 200)));
    let base = run(&DevelopParams::default());

    let mut edited = DevelopParams::default();
    edited.exposure.ev = 2.0;
    edited.vibrance = 80;
    edited.saturation = -50;
    edited.geometry.perspective.v = 40;
    edited.geometry.crop.x = 0.2;
    edited.geometry.crop.w = 0.5;
    edited.geometry.crop.angle = 7.0;
    let after = run(&edited);
    assert_eq!(base.ctx_hash, after.ctx_hash);
    assert_eq!(base.exposure_gain.to_bits(), after.exposure_gain.to_bits());
    assert_eq!(base.rgb8, after.rgb8);

    let mut turned = edited.clone();
    turned.geometry.rotate = 90;
    let mut flipped = edited;
    flipped.geometry.flip_h = true;
    assert_ne!(base.ctx_hash, run(&turned).ctx_hash);
    assert_ne!(base.ctx_hash, run(&flipped).ctx_hash);
}

// TC-UNIT-FACE-001: đổi orientation, profile ống kính hoặc ảnh nguồn ⇒ ctx hash đổi
#[test]
fn ctx_hash_follows_orientation_lens_and_source() {
    let l0 = image(30, 20, scene);
    let p = pyramid(&l0);
    let token = CancellationToken::new();
    let ctx = |exif, hash, lens| {
        let map = geom((30, 20), exif, None);
        let src = PyramidSource::new(&p, Some(&l0), &map, hash, lens).unwrap();
        let a = src.analysis_image(2048, &token).unwrap();
        assert_eq!(a.space.orientation, exif);
        assert_eq!(a.space.lens_profile_hash, lens);
        a.ctx_hash
    };
    let base = ctx(1, HASH, [0; 32]);
    assert_eq!(base, ctx(1, HASH, [0; 32]));
    for exif in 2..=8 {
        assert_ne!(base, ctx(exif, HASH, [0; 32]), "exif {exif}");
    }
    assert_ne!(base, ctx(1, HASH, [1; 32]));
    assert_ne!(base, ctx(1, "b3:ab", [0; 32]));
}

// TC-UNIT-FACE-001: gain = 0,18/median(Y) vùng giữa, kẹp [0,25; 8]
#[test]
fn exposure_gain_is_clamped() {
    let map = geom((200, 100), 1, None);
    let gain = |v: f64| analyze(&image(200, 100, |_, _| [v; 3]), &map).exposure_gain;
    assert!((gain(0.09) - 2.0).abs() < 1e-3);
    assert!((gain(0.36) - 0.5).abs() < 1e-3);
    for (v, want) in [(1e-4, 8.0), (0.0, 8.0), (-0.1, 8.0), (50.0, 0.25)] {
        assert_eq!(gain(v).to_bits(), f32::to_bits(want), "Y = {v}");
    }
    assert!((0.25..=8.0).contains(&gain(f64::NAN))); // không panic, không lan NaN

    // Chỉ vùng trung tâm 60% quyết định gain.
    let framed = image(200, 100, |x, y| {
        let centre = (40.0..160.0).contains(&x) && (20.0..80.0).contains(&y);
        [if centre { 0.09 } else { 5.0 }; 3]
    });
    assert!((analyze(&framed, &map).exposure_gain - 2.0).abs() < 1e-3);
}

// TC-UNIT-FACE-001: xám 18% → OETF sRGB; vùng sáng nén mềm, tăng đơn điệu, không cháy phẳng
#[test]
fn tone_encoding() {
    let map = geom((200, 100), 1, None);
    let a = analyze(
        &image(200, 100, |x, y| {
            [if y < 10.0 { 0.18 * (x / 10.0) } else { 0.18 }; 3]
        }),
        &map,
    );
    assert!((a.exposure_gain - 1.0).abs() < 1e-3);
    assert_eq!(a.rgb8[(50 * 200 + 100) * 3..][..3], [118; 3]); // OETF(0,18)·255 = 117,6
    let ramp: Vec<u8> = (0..200).map(|x| a.rgb8[(5 * 200 + x) * 3]).collect();
    assert!(ramp.is_sorted());
    // 0,909 → vai 0,9083 → 244,4; 0,999 → 0,9497 → 249,4; 1,791 → 253,8 (cắt cứng sẽ là 255).
    assert_eq!([ramp[50], ramp[55], ramp[99]], [244, 249, 254]);
}

// TC-UNIT-FACE-001: khung O — kích thước, orientation; ảnh nhỏ dùng nguyên cỡ
#[test]
fn oriented_frame() {
    let l0 = image(30, 20, |x, y| [0.02 + x / 200.0, 0.02 + y / 200.0, 0.1]);
    let base = analyze(&l0, &geom((30, 20), 1, None));
    assert_eq!((base.w, base.h, base.rgb8.len()), (30, 20, 1800));
    let turned = analyze(&l0, &geom((30, 20), 6, None)); // EXIF 6: xoay 90° theo chiều kim đồng hồ
    assert_eq!((turned.w, turned.h), (20, 30));
    assert_eq!(
        (turned.space.width_px_full, turned.space.height_px_full),
        (20, 30)
    );
    for (x, y) in (0..30).flat_map(|y| (0..20).map(move |x| (x, y))) {
        let got = &turned.rgb8[(y * 20 + x) * 3..][..3];
        let want = &base.rgb8[((19 - x) * 30 + y) * 3..][..3];
        assert!(
            got.iter().zip(want).all(|(a, b)| a.abs_diff(*b) <= 1),
            "({x}, {y}): {got:?} != {want:?}"
        );
    }
}

// TC-UNIT-FACE-001: mức pyramid nhỏ nhất có cạnh dài ≥ L_A; thiếu mức ⇒ lỗi, không đổi kết quả ngầm
#[test]
fn picks_smallest_sufficient_level() {
    let token = CancellationToken::new();
    let size = |w: u32, l0_given: bool, keep_from: u8, edge: u32| {
        let l0 = image(w, 40, |_, _| [0.18; 3]);
        let mut p = pyramid(&l0);
        p.trim(keep_from);
        let map = geom((w, 40), 1, None);
        let src = PyramidSource::new(&p, l0_given.then_some(&l0), &map, HASH, [0; 32]).unwrap();
        src.analysis_image(edge, &token).map(|a| (a.w, a.h)).ok()
    };
    assert_eq!(size(6000, false, 1, 2048), Some((2048, 14))); // L1 = 3000
    assert_eq!(size(6000, false, 2, 2048), None); // L2 = 1500 không đủ
    assert_eq!(size(8191, false, 2, 2048), Some((2048, 10))); // L2 = ⌈8191/4⌉ = 2048
    assert_eq!(size(3000, true, 1, 2048), Some((2048, 27))); // cần L0
    assert_eq!(size(3000, false, 1, 2048), None);
    assert_eq!(size(8191, false, 1, 4096), Some((4096, 20))); // mức P3
}

// TC-UNIT-FACE-001: sample_affine (xoay, orientation, méo ống kính) khớp tham chiếu CPU: ΔE p99 ≤ 0,5, lệch ≤ 1 bậc u8
#[test]
fn sample_affine_matches_reference() {
    let size = (1800, 1600);
    let l0 = image(size.0, size.1, scene);
    let p = pyramid(&l0);
    let token = CancellationToken::new();
    for (exif, lens) in [(1, None), (6, None), (3, Some(barrel(size)))] {
        let map = geom(size, exif, lens);
        let src = PyramidSource::new(&p, Some(&l0), &map, HASH, [0; 32]).unwrap();
        let full = src.analysis_image(2048, &token).unwrap();
        let gain = f64::from(full.exposure_gain);
        let (wo, ho) = (
            f64::from(full.space.width_px_full),
            f64::from(full.space.height_px_full),
        );
        // ROI cạnh `side` px (khung O) xoay 20° quanh tâm ảnh: L0 phóng to, L1, L2.
        for side in [200.0, 600.0, 1050.0_f64] {
            let (sin, cos) = 20.0_f64.to_radians().sin_cos();
            let k = side / 256.0;
            let row = |a: f64, b: f64, c: f64, n: f64| {
                [a * k / n, b * k / n, (c - 128.0 * k * (a + b)) / n]
            };
            let m = [row(cos, -sin, wo / 2.0, wo), row(sin, cos, ho / 2.0, ho)];
            let affine = Affine2 {
                m: m.map(|r| r.map(|v| v as f32)),
            };
            let crop = src.sample_affine(&affine, 256, 256, &token).unwrap();
            assert_eq!(crop.len(), 256 * 256 * 3);
            let (mut got, mut want) = (vec![], vec![]);
            for (i, px) in crop.chunks_exact(3).enumerate() {
                let (x, y) = ((i % 256) as f64 + 0.5, (i / 256) as f64 + 0.5);
                let o = m.map(|r| r[0] * x + r[1] * y + r[2]);
                let s = map.oriented_to_source(o).unwrap();
                let r = reference(scene(s[0], s[1]), gain);
                assert!(px.iter().zip(r).all(|(a, b)| a.abs_diff(b) <= 1));
                got.push(lab(px));
                want.push(lab(&r));
            }
            // Một bậc u8 gần trung tính đã là ΔE ≈ 0,8, nên max bị chặn bằng "≤ 1 bậc" ở trên.
            let de = image_stats(&got, &want, None);
            assert!(de.p99 <= 0.5, "exif {exif}, side {side}: {de:?}");
        }
    }
}

// TC-UNIT-FACE-001: ROI thu nhỏ > 2× so với mức nhỏ nhất ⇒ box prefilter (không răng cưa)
#[test]
fn large_roi_is_box_filtered() {
    // Sọc rộng đúng 1 px ở L4: bilinear đơn lẻ cho 0,1 hoặc 0,3; trung bình đúng là 0,2.
    let l0 = image(1600, 1600, |x, _| {
        [if x % 32.0 < 16.0 { 0.1 } else { 0.3 }; 3]
    });
    let (p, map) = (pyramid(&l0), geom((1600, 1600), 1, None));
    let src = PyramidSource::new(&p, Some(&l0), &map, HASH, [0; 32]).unwrap();
    let whole = Affine2 {
        m: [[1.0 / 10.0, 0.0, 0.0], [0.0, 1.0 / 10.0, 0.0]],
    };
    let token = CancellationToken::new();
    let gain = f64::from(src.analysis_image(2048, &token).unwrap().exposure_gain);
    let want = Transfer::Srgb.encode(0.2 * gain) * 255.0;
    let got = src.sample_affine(&whole, 10, 10, &token).unwrap();
    for v in got {
        assert!((f64::from(v) - want).abs() <= 3.0, "{v} != {want}");
    }
}

// TC-UNIT-FACE-001: ROI ngoài ảnh lặp pixel biên
#[test]
fn outside_roi_repeats_edge() {
    let size = (320, 240);
    let l0 = image(size.0, size.1, |_, _| [0.18; 3]);
    let p = pyramid(&l0);
    let token = CancellationToken::new();
    for lens in [None, Some(barrel(size))] {
        let map = geom(size, 1, lens);
        let src = PyramidSource::new(&p, Some(&l0), &map, HASH, [0; 32]).unwrap();
        let m = Affine2 {
            m: [[0.05, 0.0, -1.0], [0.0, 0.05, -1.0]],
        };
        let crop = src.sample_affine(&m, 64, 64, &token).unwrap();
        assert!(crop.iter().all(|&v| v == 118));
    }
}

// TC-UNIT-FACE-001: hủy và đầu vào sai kích thước trả lỗi có kiểu, không panic
#[test]
fn cancel_and_size_mismatch() {
    let l0 = image(300, 200, scene);
    let (p, map) = (pyramid(&l0), geom((300, 200), 1, None));
    let src = PyramidSource::new(&p, Some(&l0), &map, HASH, [0; 32]).unwrap();
    let token = CancellationToken::new();
    token.cancel();
    let m = Affine2 {
        m: [[1.0 / 256.0, 0.0, 0.0], [0.0, 1.0 / 256.0, 0.0]],
    };
    assert!(matches!(
        src.analysis_image(2048, &token),
        Err(FaceError::Cancelled)
    ));
    assert!(matches!(
        src.sample_affine(&m, 256, 256, &token),
        Err(FaceError::Cancelled)
    ));

    let other = geom((301, 200), 1, None);
    assert!(matches!(
        PyramidSource::new(&p, Some(&l0), &other, HASH, [0; 32]),
        Err(FaceError::Source(_))
    ));
    let small = image(30, 20, scene);
    assert!(matches!(
        PyramidSource::new(&p, Some(&small), &map, HASH, [0; 32]),
        Err(FaceError::Source(_))
    ));
}
