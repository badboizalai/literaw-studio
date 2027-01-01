//! T-R01-09 — N15 skin layers at the N14/A04 boundary.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp, // untouched pixels must match bit for bit
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

use literaw_ai::{
    face::{Affine2, Face, FaceId, FaceQuality, Keypoints6, PointN, Pose, RectN},
    parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
};
use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
};
use literaw_core::{
    graph::{CacheKey, Roi, develop::FeatureAnalysis},
    mask::{
        coord::{CoordMap, RenderRegion},
        stroke::{CpuStrokes, GuideSource, StrokeRasterizer},
        stroke_codec::{StrokePoint, encode},
    },
    nodes::retouch::{
        manual::{DnbManualParams, DnbSign, DnbStroke},
        skin::{SkinEdit, SkinError, SkinInputs, SkinNode, SkinSkip, SkinStatus, SkinTarget},
    },
    params::mask::{MaskError, PressureMap, Stroke},
};
use literaw_retouch::skin::{DnbScale, SkinLayer, SkinMode, SkinSmoothParams};
use tokio_util::sync::CancellationToken;

const W: u32 = 320;
const H: u32 = 160;
const FRAME: Roi = Roi {
    x: 0,
    y: 0,
    w: W,
    h: H,
};

struct Grid;

impl CoordMap for Grid {
    fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
        let s = 2f32.powi(level.into());
        [x * s / W as f32, y * s / H as f32]
    }
    fn o_pixel_size(&self) -> [u32; 2] {
        [W, H]
    }
}

impl GuideSource for Grid {
    fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        panic!("fixture uses polygon masks without a guide");
    }
}

fn region(level: u8) -> RenderRegion {
    RenderRegion {
        level,
        x: 0,
        y: 0,
        w: W >> level,
        h: H >> level,
    }
}

fn face(id: u64, width: f32) -> Face {
    Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: 0.0,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        },
        score: 1.0,
        presence: Some(1.0),
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: None,
        iod_px: width / 2.0,
        face_w_px: width,
        face_h_px: width,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 1,
    }
}

fn analysis(confidence: f32) -> FeatureAnalysis {
    let make_plane = |data, confidence| {
        MaskPlane::new(
            W,
            H,
            Affine2 {
                m: [[1.0 / W as f32, 0.0, 0.0], [0.0, 1.0 / H as f32, 0.0]],
            },
            data,
            confidence,
            MaskSource::Polygon,
        )
    };
    let owner = |x, y| {
        if !(20..140).contains(&y) || !(12..308).contains(&x) {
            255
        } else {
            u8::from(x >= 181)
        }
    };
    let plane = |id, confidence| FaceMasks {
        face_id: FaceId(id),
        // The soft plane reaches into the neighbour and background. Ownership cuts it back.
        planes: [(
            MaskClass::FaceSkin,
            make_plane(vec![255; (W * H) as usize].into(), confidence),
        )]
        .into(),
    };
    FeatureAnalysis {
        key: *blake3::hash(&confidence.to_le_bytes()).as_bytes(),
        source_size_l0: [W, H],
        coords: Arc::new(Grid),
        guide: Arc::new(Grid),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [0; 32],
            mask_w: W,
            mask_h: H,
            global: BTreeMap::default(),
            faces: vec![plane(1, confidence), plane(2, 1.0)],
            face_owner: Some(make_plane(
                (0..H)
                    .flat_map(|y| (0..W).map(move |x| owner(x, y)))
                    .collect(),
                1.0,
            )),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    }
}

fn sample(x: u32, y: u32) -> [f32; 3] {
    let l = 0.25
        + 0.016 * (x as f32 * 0.31).sin() * (y as f32 * 0.27).cos()
        + 0.023 * (x as f32 * 0.09 + y as f32 * 0.07).sin();
    if x < 12 || !(20..140).contains(&y) {
        [l + 0.21, l + 0.12, l + 0.03]
    } else {
        [l + 0.045, l, l - 0.02]
    }
}

fn image(r: RenderRegion) -> Vec<[f32; 3]> {
    let n = 1 << r.level;
    (r.y..r.y + r.h)
        .flat_map(|y| {
            (r.x..r.x + r.w).map(move |x| {
                let mut rgb = [0.0; 3];
                for dy in 0..n {
                    for dx in 0..n {
                        let p = sample(n * x + dx, n * y + dy);
                        for c in 0..3 {
                            rgb[c] += p[c];
                        }
                    }
                }
                rgb.map(|v| v / (n * n) as f32)
            })
        })
        .collect()
}

fn strong() -> SkinSmoothParams {
    SkinSmoothParams {
        mode: SkinMode::Freqsep,
        amount: 50,
        texture: 75,
        dnb: 40,
        ..Default::default()
    }
}

// TC-INT-SKIN-004
#[test]
fn skip_reasons_and_brush_fallback_follow_face_ownership() {
    let analysis = analysis(0.2);
    let cancel = CancellationToken::new();
    let read_rgb = |r| Ok(image(r));
    let inputs = SkinInputs {
        frame: [W, H],
        input_key: CacheKey([1; 32]),
        analysis: Some(&analysis),
        coords: &Grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };
    let low = face(1, 120.0);
    let mut small = face(2, 50.0);
    small.pose.yaw_deg = 50.0;
    small.face_h_px = 110.0;
    let missing = face(3, 130.0);
    let layer = SkinLayer::SkinSmooth(Some(strong()));
    let auto = |face| SkinEdit {
        target: SkinTarget::Face(face),
        layer: &layer,
        automatic: true,
        enabled: true,
        opacity: 100,
        canonical_roi: FRAME,
    };
    let node = SkinNode::default();
    let disabled = SkinEdit {
        enabled: false,
        ..auto(&low)
    };
    let prepared = node
        .prepare(
            inputs,
            &[auto(&low), auto(&small), auto(&missing), disabled],
        )
        .unwrap();
    assert_eq!(
        prepared.statuses(),
        &[
            SkinStatus::Skipped(SkinSkip::AiLowConfidence),
            SkinStatus::Skipped(SkinSkip::FaceTooSmall),
            SkinStatus::Skipped(SkinSkip::NoFace),
            SkinStatus::Inactive,
        ]
    );
    let original = image(region(0));
    assert_eq!(prepared.render(region(0), false).unwrap().pixels, original);

    let hand = node
        .prepare(
            inputs,
            &[SkinEdit {
                automatic: false,
                ..auto(&low)
            }],
        )
        .unwrap();
    assert_eq!(
        hand.statuses(),
        &[SkinStatus::Applied {
            scale_fallback: false,
            low_confidence: true
        }]
    );
    let hand = hand.render(region(0), false).unwrap().pixels;
    assert_ne!(
        hand[(80 * W + 80) as usize],
        original[(80 * W + 80) as usize]
    );
    assert_eq!(
        hand[(80 * W + 200) as usize],
        original[(80 * W + 200) as usize]
    );

    let stroke = Stroke {
        r: 0.12,
        feather: 0.5,
        flow: 1.0,
        density: 1.0,
        erase: false,
        auto_mask: false,
        pressure: PressureMap::None,
        pts: encode(
            &[StrokePoint {
                u: [0.56, 0.5],
                pressure: 1.0,
            }],
            false,
            (W as f32, H as f32),
        )
        .unwrap(),
    };
    let raster = CpuStrokes::default();
    let alpha = |r| {
        Ok(raster
            .rasterize(std::slice::from_ref(&stroke), r, &Grid, None)?
            .into_iter()
            .map(|a| f32::from(a) / 65535.0)
            .collect())
    };
    let brush = |face| SkinEdit {
        target: SkinTarget::Brush {
            face,
            key: CacheKey([4; 32]),
            alpha: &alpha,
        },
        layer: &layer,
        automatic: false,
        enabled: true,
        opacity: 100,
        canonical_roi: FRAME,
    };
    let no_ai = SkinInputs {
        analysis: None,
        ..inputs
    };
    let free = node.prepare(no_ai, &[brush(None)]).unwrap();
    assert_eq!(
        free.statuses(),
        &[SkinStatus::Applied {
            scale_fallback: true,
            low_confidence: false
        }]
    );
    let free = free.render(region(0), false).unwrap().pixels;
    let i = (80 * W + 194) as usize;
    assert_ne!(free[i], original[i]);
    assert_eq!(free[0], original[0]);
    let owned = node.prepare(inputs, &[brush(Some(&low))]).unwrap();
    assert_eq!(
        owned.render(region(0), false).unwrap().pixels[i],
        original[i]
    );
}

/// Mean SSIM of L* over 8×8 windows.
fn mean_ssim(a: &[[f64; 3]], b: &[[f64; 3]], width: usize) -> f64 {
    let window = |x0: usize, y0: usize| {
        let (mut ma, mut mb, mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for i in (0..64).map(|i| (y0 + i / 8) * width + x0 + i % 8) {
            let (a, b) = (a[i][0], b[i][0]);
            ma += a / 64.0;
            mb += b / 64.0;
            aa += a * a / 64.0;
            bb += b * b / 64.0;
            ab += a * b / 64.0;
        }
        (2.0 * ma * mb + 1.0) * (2.0 * (ab - ma * mb) + 9.0)
            / ((ma * ma + mb * mb + 1.0) * (aa - ma * ma + bb - mb * mb + 9.0))
    };
    let windows: Vec<_> = (0..a.len() / width / 8)
        .flat_map(|y| (0..width / 8).map(move |x| (8 * x, 8 * y)))
        .map(|(x, y)| window(x, y))
        .collect();
    windows.iter().sum::<f64>() / windows.len() as f64
}

// TC-INT-SKIN-005
#[test]
fn shape_reprepares_and_preview_and_export_share_bands_without_tile_seams() {
    let analysis = analysis(1.0);
    let cancel = CancellationToken::new();
    let reads = AtomicUsize::new(0);
    let read_rgb = |r| {
        reads.fetch_add(1, Relaxed);
        Ok(image(r))
    };
    let inputs = SkinInputs {
        frame: [W, H],
        input_key: CacheKey([1; 32]),
        analysis: Some(&analysis),
        coords: &Grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };
    let left = face(1, 130.0);
    let right = face(2, 110.0);
    let a = SkinLayer::SkinSmooth(Some(strong()));
    let strength = SkinLayer::SkinSmooth(Some(SkinSmoothParams {
        amount: 20,
        texture: 99,
        dnb: 12,
        fs_low: 40,
        fs_high: 20,
        ..strong()
    }));
    let shape = SkinLayer::SkinSmooth(Some(SkinSmoothParams {
        fs_radius: 1.5,
        ..strong()
    }));
    let edit = |face, layer| SkinEdit {
        target: SkinTarget::Face(face),
        layer,
        automatic: true,
        enabled: true,
        opacity: 100,
        canonical_roi: FRAME,
    };
    let node = SkinNode::default();
    let base = node.prepare(inputs, &[edit(&left, &a)]).unwrap();
    assert_eq!(reads.load(Relaxed), 1);
    let weaker = node.prepare(inputs, &[edit(&left, &strength)]).unwrap();
    assert_eq!(
        reads.load(Relaxed),
        1,
        "mix-only changes reuse the existing bands"
    );
    assert_ne!(weaker.key(), base.key());
    let shaped = node.prepare(inputs, &[edit(&left, &shape)]).unwrap();
    assert_eq!(reads.load(Relaxed), 2, "radius changes prepare new bands");
    assert_ne!(shaped.key(), base.key());
    let prepared = node
        .prepare(inputs, &[edit(&left, &a), edit(&right, &a)])
        .unwrap();
    assert_eq!(reads.load(Relaxed), 3);
    for changed in [
        SkinSmoothParams {
            dnb_scale: DnbScale::Coarse,
            ..strong()
        },
        SkinSmoothParams {
            dnb_burn: 90,
            ..strong()
        },
        SkinSmoothParams {
            dnb_contour: 80,
            ..strong()
        },
    ] {
        let reads_before = reads.load(Relaxed);
        let changed = SkinLayer::SkinSmooth(Some(changed));
        let edit = SkinEdit {
            layer: &changed,
            ..edit(&left, &a)
        };
        node.prepare(inputs, &[edit]).unwrap();
        assert_eq!(reads.load(Relaxed), reads_before + 1);
    }
    let new_input = SkinInputs {
        input_key: CacheKey([2; 32]),
        ..inputs
    };
    node.prepare(new_input, &[edit(&left, &a)]).unwrap();
    assert_eq!(reads.load(Relaxed), 7);

    let full = prepared.render(region(0), true).unwrap();
    let obs = full.observation.unwrap();
    assert_eq!(obs[0], 0.5);
    assert!(obs.iter().any(|v| (v - 0.5).abs() > 0.01));
    let mt = Mt0::new().unwrap();
    let lab = |rgb| mt.lab(rgb, 1.0);
    let mut max_de = 0.0_f64;
    for x in [0, W / 2] {
        let r = RenderRegion {
            x,
            w: W / 2,
            ..region(0)
        };
        let tile = prepared.render(r, false).unwrap();
        assert!(tile.observation.is_none());
        for (i, p) in tile.pixels.into_iter().enumerate() {
            let (c, y) = (i % r.w as usize + x as usize, i / r.w as usize);
            max_de = max_de.max(delta_e_2000(lab(p), lab(full.pixels[y * W as usize + c])));
        }
    }
    assert!(max_de <= 0.1, "tile ΔE00 max {max_de}");
    let preview = prepared.render(region(1), false).unwrap();
    let mut export_labs = Vec::new();
    let mut preview_labs = Vec::new();
    for y in 0..H as usize / 2 {
        for x in 0..W as usize / 2 {
            let i = 2 * (y * W as usize + x);
            let sum = [i, i + 1, i + W as usize, i + W as usize + 1].map(|i| full.pixels[i]);
            export_labs.push(lab(std::array::from_fn(|c| {
                sum.iter().map(|p| p[c]).sum::<f32>() / 4.0
            })));
            preview_labs.push(lab(preview.pixels[y * W as usize / 2 + x]));
        }
    }
    let mut de: Vec<_> = preview_labs
        .iter()
        .zip(&export_labs)
        .map(|(&a, &b)| delta_e_2000(a, b))
        .collect();
    de.sort_by(f64::total_cmp);
    let p95 = de[de.len() * 95 / 100];
    let ssim = mean_ssim(&preview_labs, &export_labs, W as usize / 2);
    assert!(
        p95 <= 1.0 && ssim >= 0.98,
        "preview ΔE00 p95 {p95}, SSIM {ssim}"
    );

    assert_ne!(full.pixels[(100 * W + 210) as usize], sample(210, 100));
    eprintln!("tile ΔE00 max {max_de:.6}; preview ΔE00 p95 {p95:.6}; SSIM {ssim:.6}");
}

// TC-INT-SKIN-005
// Texture-free skin with a light gradient: any ΔL at the border is a halo, not smoothing.
#[test]
fn contrasting_surroundings_leave_no_halo_at_mask_borders() {
    let skin = |x: u32, y: u32| (12..308).contains(&x) && (20..140).contains(&y);
    let scene = |x: u32, y: u32| {
        let l = 0.25 + 0.0002 * x as f32;
        match (skin(x, y), y < H / 2) {
            (true, _) => [l + 0.045, l, l - 0.02],
            (false, true) => [0.01; 3],
            (false, false) => [0.9; 3],
        }
    };
    let analysis = analysis(1.0);
    let cancel = CancellationToken::new();
    let read_rgb = |r: RenderRegion| {
        Ok((r.y..r.y + r.h)
            .flat_map(|y| (r.x..r.x + r.w).map(move |x| scene(x, y)))
            .collect())
    };
    let inputs = SkinInputs {
        frame: [W, H],
        input_key: CacheKey([3; 32]),
        analysis: Some(&analysis),
        coords: &Grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };
    let faces = [face(1, 130.0), face(2, 110.0)];
    let work = OklabWork::new().unwrap();
    let to_l = |p: [f32; 3]| work.from_work(p.map(f64::from))[0];
    for mode in [SkinMode::Highpass, SkinMode::Freqsep, SkinMode::NeutralGray] {
        let layer = SkinLayer::SkinSmooth(Some(SkinSmoothParams { mode, ..strong() }));
        let edits = faces.each_ref().map(|face| SkinEdit {
            target: SkinTarget::Face(face),
            layer: &layer,
            automatic: true,
            enabled: true,
            opacity: 100,
            canonical_roi: FRAME,
        });
        let out = SkinNode::default()
            .prepare(inputs, &edits)
            .unwrap()
            .render(region(0), false)
            .unwrap()
            .pixels;
        let mut max_dl = 0.0_f64;
        for (i, &after) in out.iter().enumerate() {
            let (x, y) = (i as u32 % W, i as u32 / W);
            let near = |v: u32, edge: u32| (edge - 2..edge + 2).contains(&v);
            let border =
                [12, 181, 308].iter().any(|&e| near(x, e)) || [20, 140].iter().any(|&e| near(y, e));
            if border {
                max_dl = max_dl.max((to_l(after) - to_l(scene(x, y))).abs());
            }
        }
        eprintln!("{mode:?}: border ΔL max {max_dl:.6}");
        assert!(max_dl <= 0.01, "{mode:?}: border ΔL {max_dl}");
    }
}

// TC-INT-SKIN-005
// Above 1024 px the bands come from a coarser level and a reduced ROI. They must still line
// up with the image, so the change is in antiphase with the blotches that smoothing removes.
#[test]
fn reduced_canonical_bands_stay_aligned_at_every_level() {
    let frame = [2400_u32, 1200];
    let blotch = |v: f32| (v * std::f32::consts::TAU / 60.0).sin();
    let scene = |r: RenderRegion| -> Vec<[f32; 3]> {
        let step = (1 << r.level) as f32;
        (r.y..r.y + r.h)
            .flat_map(|y| {
                (r.x..r.x + r.w).map(move |x| {
                    let detail = blotch((x as f32 + 0.5) * step) + blotch((y as f32 + 0.5) * step);
                    [0.25 + 0.01 * detail; 3]
                })
            })
            .collect()
    };
    let cancel = CancellationToken::new();
    let levels = std::sync::Mutex::new(Vec::new());
    let read_rgb = |r: RenderRegion| {
        levels.lock().unwrap().push(r.level);
        Ok(scene(r))
    };
    let alpha = |r: RenderRegion| Ok(vec![1.0; (r.w * r.h) as usize]);
    let layer = SkinLayer::SkinSmooth(Some(strong()));
    let edit = SkinEdit {
        target: SkinTarget::Brush {
            face: None,
            key: CacheKey([5; 32]),
            alpha: &alpha,
        },
        layer: &layer,
        automatic: false,
        enabled: true,
        opacity: 100,
        canonical_roi: Roi {
            x: 0,
            y: 0,
            w: frame[0],
            h: frame[1],
        },
    };
    let inputs = SkinInputs {
        frame,
        input_key: CacheKey([6; 32]),
        analysis: None,
        coords: &Grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };
    let prepared = SkinNode::default().prepare(inputs, &[edit]).unwrap();
    assert_eq!(
        *levels.lock().unwrap(),
        [1],
        "1200 px at L1 is enough for 1024"
    );

    let work = OklabWork::new().unwrap();
    let to_l = |p: [f32; 3]| work.from_work(p.map(f64::from))[0];
    for level in 0..=2 {
        let r = RenderRegion {
            level,
            x: 800 >> level,
            y: 400 >> level,
            w: 800 >> level,
            h: 400 >> level,
        };
        let out = prepared.render(r, false).unwrap().pixels;
        let (mut dd, mut cc, mut dc) = (0.0, 0.0, 0.0);
        for (&after, before) in out.iter().zip(scene(r)) {
            let detail = to_l(before) - to_l([0.25; 3]);
            let change = to_l(after) - to_l(before);
            dd += detail * detail;
            cc += change * change;
            dc += detail * change;
        }
        let correlation = dc / (dd * cc).sqrt();
        eprintln!("L{level}: change/detail correlation {correlation:.6}");
        assert!(correlation <= -0.995, "L{level}: correlation {correlation}");
    }
}

// TC-INT-SKIN-005
#[test]
fn manual_layers_follow_smoothing_and_measurement_reads_the_whole_stack() {
    let analysis = analysis(1.0);
    let cancel = CancellationToken::new();
    let read_rgb = |r| Ok(image(r));
    let inputs = SkinInputs {
        frame: [W, H],
        input_key: CacheKey([1; 32]),
        analysis: Some(&analysis),
        coords: &Grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };
    let left = face(1, 130.0);
    let smooth = SkinLayer::SkinSmooth(Some(SkinSmoothParams {
        mode: SkinMode::NeutralGray,
        ..strong()
    }));
    let manual = SkinLayer::DnbManual(DnbManualParams {
        skin_only: true,
        strokes: vec![DnbStroke {
            sign: DnbSign::Dodge,
            radius: 0.12,
            feather: 50,
            flow_pct: 8.0,
            pts: encode(
                &[StrokePoint {
                    u: [0.35, 0.5],
                    pressure: 1.0,
                }],
                false,
                (W as f32, H as f32),
            )
            .unwrap(),
        }],
    });
    let edit = |layer| SkinEdit {
        target: SkinTarget::Face(&left),
        layer,
        automatic: false,
        enabled: true,
        opacity: 100,
        canonical_roi: FRAME,
    };
    let node = SkinNode::default();
    let smooth_only = node.prepare(inputs, &[edit(&smooth)]).unwrap();
    let stack = node
        .prepare(inputs, &[edit(&manual), edit(&smooth)])
        .unwrap();
    let ordered = node
        .prepare(inputs, &[edit(&smooth), edit(&manual)])
        .unwrap();
    assert_eq!(stack.key(), ordered.key());
    let before = smooth_only.render(region(0), false).unwrap().pixels;
    let after = stack.render(region(0), false).unwrap().pixels;
    assert_ne!(
        before[(80 * W + 112) as usize],
        after[(80 * W + 112) as usize]
    );
    assert_eq!(
        before[(80 * W + 225) as usize],
        after[(80 * W + 225) as usize]
    );
    assert_eq!(after, ordered.render(region(0), false).unwrap().pixels);
    let measured = stack.measure_face(&left, FRAME).unwrap().unwrap();
    assert_eq!(measured.mode, Some(SkinMode::NeutralGray));
    assert!(!measured.trs_reliable);
    assert!(
        measured.mean_dl
            > smooth_only
                .measure_face(&left, FRAME)
                .unwrap()
                .unwrap()
                .mean_dl
    );
    cancel.cancel();
    assert!(matches!(
        stack.render(region(0), false),
        Err(SkinError::Cancelled)
    ));
}
