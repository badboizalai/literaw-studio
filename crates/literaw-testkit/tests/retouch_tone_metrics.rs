//! T-R03-08 — Cross-check N15 R03 SkinMetrics Lab D50 (MT-1) against `skin_shift` (SPEC-P07)
//! and verify SYN-TONE metrics, corporate caps, and tile/preview consistency.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use std::{collections::BTreeMap, sync::Arc};

use literaw_color::{
    measure::{Mt0, delta_e_2000, image_stats},
    oklab::OklabWork,
};
use literaw_core::{
    graph::{CacheKey, Roi, develop::FeatureAnalysis},
    mask::{
        coord::{CoordMap, RenderRegion},
        stroke::GuideSource,
    },
    nodes::retouch::{
        skin::SkinInputs,
        tone::{
            Affine2, Capability, Face, FaceId, FaceMasks, FaceQuality, Keypoints6, LANDMARK_COUNT,
            MaskClass, MaskPlane, MaskSet, MaskSource, Point3N, PointN, Pose, RectN, ToneEdit,
            ToneInputs, ToneNode, face_regions,
        },
    },
    params::mask::MaskError,
};
use literaw_retouch::{
    guard::{FaceInputs, Rule, face_rules, resolve as resolve_context},
    tone::{ApplyTo, SkinEvenParams, SkinRednessParams, SkinToneParams, ToneLayer, TonePreset},
};
use literaw_testkit::{
    skin_shift::skin_shift,
    syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, GROUPS_L_STAR, SynTone, syn_tone},
};
use tokio_util::sync::CancellationToken;

const CHIN: usize = 152;

struct Grid {
    w: u32,
    h: u32,
}

impl CoordMap for Grid {
    fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
        let s = 2f32.powi(level.into());
        [x * s / self.w as f32, y * s / self.h as f32]
    }
    fn o_pixel_size(&self) -> [u32; 2] {
        [self.w, self.h]
    }
    fn o_to_s_l0(&self, [u, v]: [f32; 2]) -> Option<[f64; 2]> {
        Some([f64::from(u * self.w as f32), f64::from(v * self.h as f32)])
    }
}

impl GuideSource for Grid {
    fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        panic!("polygon masks need no guide");
    }
}

fn syn_face(t: &SynTone) -> Face {
    let (cx, cy) = (0.8 * t.face_w, 0.75 * t.face_w);
    let (fw, fh) = (t.width as f32, t.height as f32);
    let at = |u: f32, v: f32| Point3N {
        x: (cx + u * t.face_w) / fw,
        y: (cy + v * t.face_w) / fh,
        z: 0.0,
    };
    let mut points = Box::new([at(0.0, 0.0); LANDMARK_COUNT]);
    points[usize::from(face_regions::CHEEK_LEFT)] = at(0.33, 0.28);
    points[usize::from(face_regions::CHEEK_RIGHT)] = at(-0.33, 0.28);
    points[usize::from(face_regions::EYE_CORNER_OUTER_LEFT)] = at(0.15, -0.08);
    points[usize::from(face_regions::EYE_CORNER_OUTER_RIGHT)] = at(-0.15, -0.08);
    points[CHIN] = at(0.0, 0.65);

    let ring = [[-0.08, -0.05], [0.08, -0.05], [0.08, 0.05], [-0.08, 0.05]];
    for (patch, [u, v]) in [
        (face_regions::SKIN_PATCH_LEFT, [0.24, 0.10]),
        (face_regions::SKIN_PATCH_RIGHT, [-0.24, 0.10]),
        (face_regions::SKIN_PATCH_FOREHEAD, [0.0, -0.38]),
    ] {
        for (&idx, [du, dv]) in patch.iter().zip(ring) {
            points[usize::from(idx)] = at(u + du, v + dv);
        }
    }
    let oval_len = face_regions::FACE_OVAL.len() as f32;
    for (k, &idx) in face_regions::FACE_OVAL.iter().enumerate() {
        let theta = std::f32::consts::TAU * k as f32 / oval_len;
        points[usize::from(idx)] = at(0.50 * theta.cos(), 0.65 * theta.sin());
    }
    Face {
        face_id: FaceId(7),
        bbox: RectN {
            x: (cx - 0.5 * t.face_w) / fw,
            y: (cy - 0.65 * t.face_w) / fh,
            w: t.face_w / fw,
            h: t.face_h / fh,
        },
        score: 1.0,
        presence: Some(1.0),
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: Some(points),
        iod_px: 0.45 * t.face_w,
        face_w_px: t.face_w,
        face_h_px: t.face_h,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 1,
    }
}

fn plane_u8(w: u32, h: u32, data: Vec<u8>) -> MaskPlane {
    MaskPlane::new(
        w,
        h,
        Affine2 {
            m: [[1.0 / w as f32, 0.0, 0.0], [0.0, 1.0 / h as f32, 0.0]],
        },
        data.into(),
        1.0,
        MaskSource::Polygon,
    )
}

fn syn_analysis(t: &SynTone, face: &Face) -> FeatureAnalysis {
    let to_u8 = |v: &[f32]| -> Vec<u8> {
        v.iter()
            .map(|&a| (a.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect()
    };
    let face_plane = plane_u8(t.width, t.height, to_u8(&t.face));
    let neck_plane = plane_u8(t.width, t.height, to_u8(&t.neck));
    let body_plane = plane_u8(t.width, t.height, to_u8(&t.body));
    let owner = plane_u8(
        t.width,
        t.height,
        t.face
            .iter()
            .map(|&a| if a > 0.0 { 0 } else { 255 })
            .collect(),
    );
    let mut key = [0u8; 32];
    key[..8].copy_from_slice(&t.fnv1a().to_le_bytes());
    FeatureAnalysis {
        key,
        source_size_l0: [t.width, t.height],
        coords: Arc::new(Grid {
            w: t.width,
            h: t.height,
        }),
        guide: Arc::new(Grid {
            w: t.width,
            h: t.height,
        }),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [0; 32],
            mask_w: t.width,
            mask_h: t.height,
            global: BTreeMap::from([(MaskClass::BodySkin, body_plane)]),
            faces: vec![FaceMasks {
                face_id: face.face_id,
                planes: BTreeMap::from([
                    (MaskClass::FaceSkin, face_plane),
                    (MaskClass::Neck, neck_plane),
                ]),
            }],
            face_owner: Some(owner),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    }
}

fn read_mip(l0: &[[f32; 3]], [w, h]: [u32; 2], r: RenderRegion) -> Vec<[f32; 3]> {
    let step = 1u32 << r.level;
    let mut out = Vec::with_capacity((r.w * r.h) as usize);
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let mut sum = [0.0_f32; 3];
            let mut count = 0u32;
            for dy in 0..step {
                let sy = (y * step + dy).min(h - 1);
                for dx in 0..step {
                    let sx = (x * step + dx).min(w - 1);
                    let p = l0[(sy * w + sx) as usize];
                    for c in 0..3 {
                        sum[c] += p[c];
                    }
                    count += 1;
                }
            }
            out.push(sum.map(|v| v / count as f32));
        }
    }
    out
}

// TC-INT-SKIN-071
#[test]
fn mean_dlab_matches_known_mt1_delta_and_p07_skin_shift() {
    let (w, h) = (160u32, 160u32);
    let roi = Roi { x: 0, y: 0, w, h };
    let ok = OklabWork::new().unwrap();
    let mt = Mt0::new().unwrap();

    // Known flat skin patch inside a binary mask (W_f = 100 ≤ 384 → measured directly at L0).
    let before_rgb = ok
        .work_from_lch([0.66, 0.085, 50.0_f64.to_radians()])
        .map(|v| v as f32);
    let after_rgb = ok
        .work_from_lch([0.70, 0.075, 46.5_f64.to_radians()])
        .map(|v| v as f32);
    let face_mask: Vec<bool> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (30..130).contains(&x) && (20..120).contains(&y)))
        .collect();
    let before_img: Vec<[f32; 3]> = vec![before_rgb; (w * h) as usize];
    let after_img: Vec<[f32; 3]> = face_mask
        .iter()
        .map(|&m| if m { after_rgb } else { before_rgb })
        .collect();

    let face_id = FaceId(99);
    let face = Face {
        face_id,
        bbox: RectN {
            x: 30.0 / w as f32,
            y: 20.0 / h as f32,
            w: 100.0 / w as f32,
            h: 100.0 / h as f32,
        },
        score: 1.0,
        presence: Some(1.0),
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: None,
        iod_px: 45.0,
        face_w_px: 100.0,
        face_h_px: 100.0,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 1,
    };
    let analysis = FeatureAnalysis {
        key: [5; 32],
        source_size_l0: [w, h],
        coords: Arc::new(Grid { w, h }),
        guide: Arc::new(Grid { w, h }),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [0; 32],
            mask_w: w,
            mask_h: h,
            global: BTreeMap::default(),
            faces: vec![FaceMasks {
                face_id,
                planes: BTreeMap::from([(
                    MaskClass::FaceSkin,
                    plane_u8(w, h, face_mask.iter().map(|&m| u8::from(m) * 255).collect()),
                )]),
            }],
            face_owner: None,
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    };
    let grid = Grid { w, h };
    let cancel = CancellationToken::new();
    let read_before = |r| Ok(read_mip(&before_img, [w, h], r));
    let read_after = |r| Ok(read_mip(&after_img, [w, h], r));
    let n15_inputs = SkinInputs {
        frame: [w, h],
        input_key: CacheKey([1; 32]),
        analysis: Some(&analysis),
        coords: &grid,
        read_rgb: &read_before,
        cancel: &cancel,
    };
    let after_inputs = SkinInputs {
        input_key: CacheKey([2; 32]),
        read_rgb: &read_after,
        ..n15_inputs
    };

    // Pass known before -> after through ToneNode with no extra R03 edits to test pure measurement.
    let node = ToneNode::default();
    let prepared = node
        .prepare(
            ToneInputs {
                source: after_inputs,
                n15_input: Some(n15_inputs),
                max_delta_l: 8.0,
            },
            &[],
        )
        .unwrap();
    let metrics = prepared.measure_face(&face, roi).unwrap().unwrap();
    let shift = skin_shift(&before_img, &after_img, Some(&face_mask)).unwrap();
    let lab_before = mt.mt1(before_rgb);
    let lab_after = mt.mt1(after_rgb);
    let expected_dl = (lab_after[0] - lab_before[0]) as f32;

    assert!(
        (metrics.mean_dlab[0] - expected_dl).abs() < 1e-3,
        "{metrics:?}"
    );
    assert!(
        (metrics.mean_dlab[1] - shift.d_hue_deg).abs() < 1e-3,
        "mean_dlab[1]={} vs skin_shift.d_hue_deg={}",
        metrics.mean_dlab[1],
        shift.d_hue_deg
    );
    assert!(
        (metrics.mean_dlab[2] - shift.d_chroma).abs() < 1e-3,
        "mean_dlab[2]={} vs skin_shift.d_chroma={}",
        metrics.mean_dlab[2],
        shift.d_chroma
    );
    assert!(metrics.face_neck_de.is_none(), "no neck plane => None");

    // Now test an actual skin_tone preset and cross-check its mean_dlab against skin_shift.
    let preset = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::CoolWhite,
        amount: 80,
        apply_to: ApplyTo::FaceOnly,
    });
    let applied = node
        .prepare(
            ToneInputs::from_n15(n15_inputs),
            &[ToneEdit {
                layer: Some(&preset),
                face: Some(&face),
                canonical_roi: roi,
                opacity: 100,
                enabled: true,
                automatic: false,
            }],
        )
        .unwrap();
    let rendered = applied
        .render(RenderRegion {
            level: 0,
            x: 0,
            y: 0,
            w,
            h,
        })
        .unwrap();
    let m = applied.measure_face(&face, roi).unwrap().unwrap();
    let s = skin_shift(&before_img, &rendered, Some(&face_mask)).unwrap();
    assert_eq!(m.tone_preset.as_deref(), Some("cool_white"));
    assert!(m.tone_amount > 0 && m.tone_amount <= 80);
    assert!(
        (m.mean_dlab[1] - s.d_hue_deg).abs() < 1e-3,
        "{} vs {}",
        m.mean_dlab[1],
        s.d_hue_deg
    );
    assert!(
        (m.mean_dlab[2] - s.d_chroma).abs() < 1e-3,
        "{} vs {}",
        m.mean_dlab[2],
        s.d_chroma
    );
}

// TC-INT-SKIN-071, TC-INT-SKIN-072
#[test]
fn syn_tone_stack_metrics_corporate_cap_and_tile_preview_parity() {
    let ok = OklabWork::new().unwrap();
    let mt = Mt0::new().unwrap();
    let cancel = CancellationToken::new();

    for (group, &group_l_star) in GROUPS_L_STAR.iter().enumerate() {
        let t = syn_tone(group, DEFAULT_FACE_W, DEFAULT_SEED);
        let l0: Vec<[f32; 3]> = t
            .lab
            .iter()
            .map(|p| ok.to_work(p.map(f64::from)).map(|c| c as f32))
            .collect();
        let face = syn_face(&t);
        let analysis = syn_analysis(&t, &face);
        let grid = Grid {
            w: t.width,
            h: t.height,
        };
        let roi = Roi {
            x: 0,
            y: 0,
            w: t.width,
            h: t.height,
        };
        let read_rgb = |r| Ok(read_mip(&l0, [t.width, t.height], r));
        let source = SkinInputs {
            frame: [t.width, t.height],
            input_key: CacheKey([group as u8 + 1; 32]),
            analysis: Some(&analysis),
            coords: &grid,
            read_rgb: &read_rgb,
            cancel: &cancel,
        };

        let redness = ToneLayer::Redness(SkinRednessParams {
            amount: 80,
            keep_flush: 40,
        });
        let even = ToneLayer::Even(SkinEvenParams {
            amount: 70,
            keep_flush: 40,
            body_match: 100,
        });
        let tone = ToneLayer::Tone(SkinToneParams {
            preset: TonePreset::CoolWhite,
            amount: 100,
            apply_to: ApplyTo::AllSkin,
        });
        let edits = [&redness, &even, &tone].map(|layer| ToneEdit {
            layer: Some(layer),
            face: Some(&face),
            canonical_roi: roi,
            opacity: 100,
            enabled: true,
            automatic: false,
        });

        let node = ToneNode::default();
        let prepared = node
            .prepare(ToneInputs::from_n15(source).with_max_delta_l(4.0), &edits)
            .unwrap();
        let metrics = prepared.measure_face(&face, roi).unwrap().unwrap();
        assert_eq!(metrics.tone_preset.as_deref(), Some("cool_white"));
        assert!(
            metrics.mean_dlab[0] <= 4.05,
            "group {group}: {:?}",
            metrics.mean_dlab
        );
        let [de_before, de_after] = metrics.face_neck_de.expect("SYN-TONE has neck");
        assert!(
            de_after < de_before,
            "group {group}: body_match + all_skin lowers ΔE {de_before} -> {de_after}"
        );

        // R06 corporate context: no G-05 warning since ΔL* <= 4 and face-neck ΔE decreased.
        let mut corporate = resolve_context("corporate", None, Some(2)).context;
        corporate.max_delta_l = 4.0;
        let warnings = face_rules(
            &FaceInputs {
                face_id: metrics.face_id.clone(),
                skin: Some(metrics),
                features: None,
                liquify: None,
                skin_line_dev_deg: None,
            },
            &corporate,
        );
        assert!(
            !warnings.iter().any(|w| w.rule == Rule::G05),
            "group {group}: unexpected G-05 {warnings:?}"
        );

        // Tile vs full ≤ 0.1 and preview (L1) vs export (L0) p95 ≤ 1.0 on SYN-TONE.
        let full = prepared
            .render(RenderRegion {
                level: 0,
                x: 0,
                y: 0,
                w: t.width,
                h: t.height,
            })
            .unwrap();
        let mid_x = t.width / 2;
        let mid_y = t.height / 3;
        let mut max_tile_de = 0.0_f64;
        for (tx, ty, tw, th) in [
            (0, 0, mid_x, mid_y),
            (mid_x, 0, t.width - mid_x, mid_y),
            (0, mid_y, mid_x, t.height - mid_y),
            (mid_x, mid_y, t.width - mid_x, t.height - mid_y),
        ] {
            let tile = prepared
                .render(RenderRegion {
                    level: 0,
                    x: tx,
                    y: ty,
                    w: tw,
                    h: th,
                })
                .unwrap();
            for row in 0..th {
                for col in 0..tw {
                    let a = tile[(row * tw + col) as usize];
                    let b = full[((ty + row) * t.width + (tx + col)) as usize];
                    max_tile_de = max_tile_de.max(delta_e_2000(mt.mt1(a), mt.mt1(b)));
                }
            }
        }
        assert!(
            max_tile_de <= 0.1,
            "SYN-TONE group {group}: tile ΔE00 max {max_tile_de}"
        );

        let pw = t.width.div_ceil(2);
        let ph = t.height.div_ceil(2);
        let preview = prepared
            .render(RenderRegion {
                level: 1,
                x: 0,
                y: 0,
                w: pw,
                h: ph,
            })
            .unwrap();
        let (mut export_labs, mut preview_labs) = (Vec::new(), Vec::new());
        for y in 0..(t.height / 2) as usize {
            for x in 0..(t.width / 2) as usize {
                let w0 = t.width as usize;
                let i = 2 * (y * w0 + x);
                let quad = [i, i + 1, i + w0, i + w0 + 1].map(|k| full[k]);
                let avg = std::array::from_fn(|c| quad.iter().map(|p| p[c]).sum::<f32>() / 4.0);
                export_labs.push(mt.mt1(avg));
                preview_labs.push(mt.mt1(preview[y * pw as usize + x]));
            }
        }
        let stats = image_stats(&export_labs, &preview_labs, None);
        eprintln!(
            "SYN-TONE L* {group_l_star}: tile max ΔE00 = {max_tile_de:.6}, preview vs export p95 = {:.6}",
            stats.p95
        );
        assert!(
            stats.p95 <= 1.0,
            "SYN-TONE group {group}: preview vs export ΔE00 p95 {}",
            stats.p95
        );
    }
}
