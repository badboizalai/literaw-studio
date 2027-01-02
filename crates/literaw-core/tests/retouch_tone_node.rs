//! T-R03-08 — N15 R03 integration: DEC-074 order, cache, tile/preview, GPU parity,
//! SkinMetrics, capability/mask fallbacks, multi-face, and legacy layers.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp, // untouched pixels must match bit for bit
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use literaw_ai::{
    face::{
        Affine2, Face, FaceId, FaceQuality, Keypoints6, LANDMARK_COUNT, Point3N, PointN, Pose,
        RectN,
        regions::{
            CHEEK_LEFT, CHEEK_RIGHT, EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT, FACE_OVAL,
            SKIN_PATCH_FOREHEAD, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT,
        },
    },
    parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
};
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
        skin::{SkinEdit, SkinError, SkinInputs, SkinNode, SkinSkip, SkinStatus, SkinTarget},
        tone::{ToneEdit, ToneInputs, ToneNode, ToneStatus},
    },
    params::mask::MaskError,
};
use literaw_gpu::{
    nodes::retouch_tone::RetouchTone,
    selftest::{SelftestConfig, acquire_adapter},
};
use literaw_retouch::{
    guard::{FaceInputs, Rule, face_rules, resolve as resolve_context},
    skin::{SkinLayer, SkinMode, SkinSmoothParams},
    tone::{
        ApplyTo, SkinEvenParams, SkinRednessParams, SkinToneParams, ToneLayer, TonePreset,
        decode_layer,
    },
};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use wgpu::util::DeviceExt;

const W: u32 = 320;
const H: u32 = 280;
const FRAME: Roi = Roi {
    x: 0,
    y: 0,
    w: W,
    h: H,
};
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

fn region(level: u8) -> RenderRegion {
    RenderRegion {
        level,
        x: 0,
        y: 0,
        w: W >> level,
        h: H >> level,
    }
}

fn make_face(id: u64, cx: f32, cy: f32, face_w: f32, frame: [u32; 2]) -> Face {
    let [fw, fh] = frame.map(|v| v as f32);
    let mut points = Box::new(
        [Point3N {
            x: cx / fw,
            y: cy / fh,
            z: 0.0,
        }; LANDMARK_COUNT],
    );
    let at = |u: f32, v: f32| Point3N {
        x: (cx + u * face_w) / fw,
        y: (cy + v * face_w) / fh,
        z: 0.0,
    };
    points[usize::from(CHEEK_LEFT)] = at(0.28, 0.22);
    points[usize::from(CHEEK_RIGHT)] = at(-0.28, 0.22);
    points[usize::from(EYE_CORNER_OUTER_LEFT)] = at(0.16, -0.08);
    points[usize::from(EYE_CORNER_OUTER_RIGHT)] = at(-0.16, -0.08);
    points[CHIN] = at(0.0, 0.50);

    let ring = [[-0.08, -0.05], [0.08, -0.05], [0.08, 0.05], [-0.08, 0.05]];
    for (patch, [u, v]) in [
        (SKIN_PATCH_LEFT, [0.22, 0.08]),
        (SKIN_PATCH_RIGHT, [-0.22, 0.08]),
        (SKIN_PATCH_FOREHEAD, [0.0, -0.28]),
    ] {
        for (&idx, [du, dv]) in patch.iter().zip(ring) {
            points[usize::from(idx)] = at(u + du, v + dv);
        }
    }
    let oval_len = FACE_OVAL.len() as f32;
    for (k, &idx) in FACE_OVAL.iter().enumerate() {
        let theta = std::f32::consts::TAU * k as f32 / oval_len;
        points[usize::from(idx)] = at(0.48 * theta.cos(), 0.52 * theta.sin());
    }

    Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: (cx - 0.5 * face_w) / fw,
            y: (cy - 0.55 * face_w) / fh,
            w: face_w / fw,
            h: 1.1 * face_w / fh,
        },
        score: 1.0,
        presence: Some(1.0),
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: Some(points),
        iod_px: face_w * 0.45,
        face_w_px: face_w,
        face_h_px: face_w,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 1,
    }
}

fn plane_from_fn(w: u32, h: u32, confidence: f32, f: impl Fn(u32, u32) -> u8) -> MaskPlane {
    let mut data = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            data.push(f(x, y));
        }
    }
    MaskPlane::new(
        w,
        h,
        Affine2 {
            m: [[1.0 / w as f32, 0.0, 0.0], [0.0, 1.0 / h as f32, 0.0]],
        },
        data.into(),
        confidence,
        MaskSource::Polygon,
    )
}

#[derive(Clone, Copy)]
struct SceneCfg {
    capability: Capability,
    face_conf: f32,
    body_conf: Option<f32>,
    neck_conf: Option<f32>,
    protect: bool,
    two_faces: bool,
}

impl Default for SceneCfg {
    fn default() -> Self {
        Self {
            capability: Capability::Reduced,
            face_conf: 1.0,
            body_conf: Some(1.0),
            neck_conf: Some(1.0),
            protect: true,
            two_faces: false,
        }
    }
}

/// Single-face centre (160, 80, W_f=110) or two-face centres (95, 80, W_f=96) & (225, 80, W_f=96).
fn build_analysis(cfg: SceneCfg) -> (FeatureAnalysis, Vec<Face>) {
    let faces = if cfg.two_faces {
        vec![
            make_face(1, 95.0, 80.0, 96.0, [W, H]),
            make_face(2, 225.0, 80.0, 96.0, [W, H]),
        ]
    } else {
        vec![make_face(1, 160.0, 80.0, 110.0, [W, H])]
    };

    let face_ellipse = |face: &Face, x: u32, y: u32| -> bool {
        let cx = (face.bbox.x + 0.5 * face.bbox.w) * W as f32;
        let cy = (face.bbox.y + 0.5 * face.bbox.h) * H as f32;
        let rx = 0.48 * face.face_w_px;
        let ry = 0.52 * face.face_w_px;
        let dx = (x as f32 + 0.5 - cx) / rx;
        let dy = (y as f32 + 0.5 - cy) / ry;
        dx * dx + dy * dy <= 1.0
    };
    let neck_box = |face: &Face, x: u32, y: u32| -> bool {
        let cx = (face.bbox.x + 0.5 * face.bbox.w) * W as f32;
        let cy = (face.bbox.y + 0.5 * face.bbox.h) * H as f32;
        let chin = cy + 0.50 * face.face_w_px;
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        !face_ellipse(face, x, y)
            && (px - cx).abs() <= 0.25 * face.face_w_px
            && py >= chin - 2.0
            && py <= chin + 0.55 * face.face_w_px
    };
    let lip_box = |face: &Face, x: u32, y: u32| -> bool {
        let cx = (face.bbox.x + 0.5 * face.bbox.w) * W as f32;
        let cy = (face.bbox.y + 0.5 * face.bbox.h) * H as f32;
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        (px - cx).abs() <= 0.14 * face.face_w_px && (py - (cy + 0.28 * face.face_w_px)).abs() <= 5.0
    };

    let mut face_masks = Vec::new();
    for face in &faces {
        let mut planes = BTreeMap::new();
        let conf = if face.face_id == FaceId(1) {
            cfg.face_conf
        } else {
            1.0
        };
        planes.insert(
            MaskClass::FaceSkin,
            plane_from_fn(W, H, conf, |x, y| u8::from(face_ellipse(face, x, y)) * 255),
        );
        if let Some(neck_c) = cfg.neck_conf {
            planes.insert(
                MaskClass::Neck,
                plane_from_fn(W, H, neck_c, |x, y| u8::from(neck_box(face, x, y)) * 255),
            );
        }
        if cfg.protect {
            planes.insert(
                MaskClass::Protect,
                plane_from_fn(W, H, 1.0, |x, y| u8::from(lip_box(face, x, y)) * 255),
            );
        }
        face_masks.push(FaceMasks {
            face_id: face.face_id,
            planes,
        });
    }

    let mut global = BTreeMap::new();
    if let Some(body_c) = cfg.body_conf {
        global.insert(
            MaskClass::BodySkin,
            plane_from_fn(W, H, body_c, |x, y| {
                let on_face = faces.iter().any(|f| face_ellipse(f, x, y));
                let on_body = (130..255).contains(&y) && (95..225).contains(&x);
                u8::from(on_body && !on_face) * 255
            }),
        );
    }

    let face_owner = Some(plane_from_fn(W, H, 1.0, |x, y| {
        faces
            .iter()
            .enumerate()
            .find(|(_, f)| face_ellipse(f, x, y))
            .map_or(255, |(i, _)| i as u8)
    }));

    let mut hasher = blake3::Hasher::new();
    hasher.update(&[
        cfg.capability as u8,
        u8::from(cfg.protect),
        u8::from(cfg.two_faces),
    ]);
    hasher.update(&cfg.face_conf.to_le_bytes());
    if let Some(b) = cfg.body_conf {
        hasher.update(&b.to_le_bytes());
    }
    if let Some(n) = cfg.neck_conf {
        hasher.update(&n.to_le_bytes());
    }

    let analysis = FeatureAnalysis {
        key: *hasher.finalize().as_bytes(),
        source_size_l0: [W, H],
        coords: Arc::new(Grid { w: W, h: H }),
        guide: Arc::new(Grid { w: W, h: H }),
        masks: Arc::new(MaskSet {
            capability: cfg.capability,
            faceset_hash: [0; 32],
            mask_w: W,
            mask_h: H,
            global,
            faces: face_masks,
            face_owner,
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    };
    (analysis, faces)
}

/// Synthetic skin scene in linear Rec.2020 with blotches, a red patch, darker neck/body,
/// and a skin-coloured background outside the mask (to test mask isolation).
fn scene_sample(ok: &OklabWork, x: u32, y: u32) -> [f32; 3] {
    let xf = x as f32 + 0.5;
    let yf = y as f32 + 0.5;
    let in_body = (130..255).contains(&y) && (95..225).contains(&x);
    let mottle_a = 0.009 * (xf * 0.14).sin() * (yf * 0.12).cos();
    let mottle_b = 0.009 * (xf * 0.11 + yf * 0.09).cos();
    let spot_x = xf - 180.0;
    let spot_y = yf - 92.0;
    let red_patch = if spot_x * spot_x + spot_y * spot_y <= 8.0 * 8.0 {
        0.036
    } else {
        0.0
    };
    let lab = if in_body {
        [0.64, 0.050 + 0.5 * mottle_a, 0.072 + 0.5 * mottle_b]
    } else {
        [
            0.70 + 0.012 * ((xf - 160.0) / 160.0),
            0.054 + mottle_a + red_patch,
            0.064 + mottle_b,
        ]
    };
    ok.to_work(lab.map(f64::from)).map(|c| c as f32)
}

fn render_scene(ok: &OklabWork, r: RenderRegion) -> Vec<[f32; 3]> {
    let n = 1u32 << r.level;
    (r.y..r.y + r.h)
        .flat_map(|y| {
            (r.x..r.x + r.w).map(move |x| {
                let mut sum = [0.0_f32; 3];
                for dy in 0..n {
                    for dx in 0..n {
                        let p = scene_sample(ok, n * x + dx, n * y + dy);
                        for c in 0..3 {
                            sum[c] += p[c];
                        }
                    }
                }
                sum.map(|v| v / (n * n) as f32)
            })
        })
        .collect()
}

fn tone_edit<'a>(face: Option<&'a Face>, layer: Option<&'a ToneLayer>) -> ToneEdit<'a> {
    ToneEdit {
        layer,
        face,
        canonical_roi: FRAME,
        opacity: 100,
        enabled: true,
        automatic: false,
    }
}

// TC-INT-SKIN-071
#[test]
fn skin_metrics_track_version_caps_neck_and_feed_r06() {
    let ok = OklabWork::new().unwrap();
    let (analysis, faces) = build_analysis(SceneCfg::default());
    let face = &faces[0];
    let cancel = CancellationToken::new();
    let read_rgb = |r| Ok(render_scene(&ok, r));
    let grid = Grid { w: W, h: H };
    let source = SkinInputs {
        frame: [W, H],
        input_key: CacheKey([10; 32]),
        analysis: Some(&analysis),
        coords: &grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };

    let node = ToneNode::default();
    let keep = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::Keep,
        amount: 100,
        apply_to: ApplyTo::AllSkin,
    });
    let cool_40 = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::CoolWhite,
        amount: 40,
        apply_to: ApplyTo::AllSkin,
    });
    let cool_100 = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::CoolWhite,
        amount: 100,
        apply_to: ApplyTo::AllSkin,
    });
    let cool_face_only = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::CoolWhite,
        amount: 100,
        apply_to: ApplyTo::FaceOnly,
    });

    let p_keep = node
        .prepare(
            ToneInputs::from_n15(source),
            &[tone_edit(Some(face), Some(&keep))],
        )
        .unwrap();
    let m_keep = p_keep.measure_face(face, FRAME).unwrap().unwrap();
    assert_eq!(m_keep.face_id, format!("{:016x}", face.face_id.0));
    assert_eq!(m_keep.tone_preset, None);
    assert_eq!(m_keep.tone_amount, 0);
    assert!(m_keep.mean_dlab.iter().all(|&v| v.abs() < 1e-5));
    let [de_before, de_after] = m_keep.face_neck_de.expect("reliable neck gives ΔE00");
    assert!((de_before - de_after).abs() < 1e-4 && de_before > 1.0);

    let p_40 = node
        .prepare(
            ToneInputs::from_n15(source),
            &[tone_edit(Some(face), Some(&cool_40))],
        )
        .unwrap();
    let p_100 = node
        .prepare(
            ToneInputs::from_n15(source),
            &[tone_edit(Some(face), Some(&cool_100))],
        )
        .unwrap();
    assert_ne!(p_keep.key(), p_40.key());
    assert_ne!(p_40.key(), p_100.key());

    let m_40 = p_40.measure_face(face, FRAME).unwrap().unwrap();
    let m_100 = p_100.measure_face(face, FRAME).unwrap().unwrap();
    assert_eq!(m_40.tone_preset.as_deref(), Some("cool_white"));
    assert_eq!(m_100.tone_preset.as_deref(), Some("cool_white"));
    assert!(m_40.tone_amount > 0 && m_40.tone_amount <= 40);
    assert!(m_100.tone_amount > m_40.tone_amount);
    assert!(m_100.mean_dlab[0] > m_40.mean_dlab[0]);
    assert!(m_100.mean_dlab[1] > 0.0 && m_100.mean_dlab[2] > 0.0);
    let [b100, a100] = m_100.face_neck_de.unwrap();
    assert!((b100 - de_before).abs() < 1e-3);
    assert!(a100 - b100 <= 0.51, "all_skin cap: {b100} -> {a100}");

    // Opacity scales effective tone_amount and floors to integer %.
    let p_op = node
        .prepare(
            ToneInputs::from_n15(source),
            &[ToneEdit {
                opacity: 50,
                ..tone_edit(Some(face), Some(&cool_100))
            }],
        )
        .unwrap();
    let m_op = p_op.measure_face(face, FRAME).unwrap().unwrap();
    assert!(m_op.tone_amount <= 50 && m_op.tone_amount > 0);

    // FaceOnly without body raises face-neck ΔE00; R06 G-05 decides the warning (not R03).
    let p_face_only = node
        .prepare(
            ToneInputs::from_n15(source),
            &[tone_edit(Some(face), Some(&cool_face_only))],
        )
        .unwrap();
    let m_face_only = p_face_only.measure_face(face, FRAME).unwrap().unwrap();
    let [bf, af] = m_face_only.face_neck_de.unwrap();
    assert!(af > bf, "face_only increases face-neck ΔE00: {bf} -> {af}");
    let r06_warnings = face_rules(
        &FaceInputs {
            face_id: m_face_only.face_id.clone(),
            skin: Some(m_face_only),
            features: None,
            liquify: None,
            skin_line_dev_deg: Some(15.0),
        },
        &resolve_context("none", None, Some(2)).context,
    );
    // Active non-keep tone suppresses G-06; R06 decides G-05 if after > 4 and increase > 0.5.
    assert!(!r06_warnings.iter().any(|w| w.rule == Rule::G06));

    // With keep (tone_preset == None), R06 G-06 fires when skin_line_dev_deg > 12.
    let r06_keep = face_rules(
        &FaceInputs {
            face_id: m_keep.face_id.clone(),
            skin: Some(m_keep),
            features: None,
            liquify: None,
            skin_line_dev_deg: Some(15.0),
        },
        &resolve_context("none", None, Some(2)).context,
    );
    assert!(r06_keep.iter().any(|w| w.rule == Rule::G06));
}

// TC-INT-SKIN-072
#[test]
fn dec074_order_cache_tile_and_preview_export_match() {
    let ok = OklabWork::new().unwrap();
    let (analysis, faces) = build_analysis(SceneCfg::default());
    let face = &faces[0];
    let cancel = CancellationToken::new();
    let reads = AtomicUsize::new(0);
    let read_rgb = |r| {
        reads.fetch_add(1, Relaxed);
        Ok(render_scene(&ok, r))
    };
    let grid = Grid { w: W, h: H };
    let source = SkinInputs {
        frame: [W, H],
        input_key: CacheKey([21; 32]),
        analysis: Some(&analysis),
        coords: &grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };

    let redness = ToneLayer::Redness(SkinRednessParams {
        amount: 80,
        keep_flush: 40,
    });
    let redness_low = ToneLayer::Redness(SkinRednessParams {
        amount: 35,
        keep_flush: 20,
    });
    let even = ToneLayer::Even(SkinEvenParams {
        amount: 70,
        keep_flush: 40,
        body_match: 60,
    });
    let even_low = ToneLayer::Even(SkinEvenParams {
        amount: 30,
        keep_flush: 10,
        body_match: 20,
    });
    let tone = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::Cream,
        amount: 75,
        apply_to: ApplyTo::AllSkin,
    });
    let tone_alt = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::Honey,
        amount: 60,
        apply_to: ApplyTo::AllSkin,
    });

    let node = ToneNode::default();
    let scrambled = node
        .prepare(
            ToneInputs::from_n15(source),
            &[
                tone_edit(Some(face), Some(&tone)),
                tone_edit(Some(face), Some(&even)),
                tone_edit(Some(face), Some(&redness)),
            ],
        )
        .unwrap();
    let reads_after_first = reads.load(Relaxed);
    assert!(reads_after_first >= 1);

    // Same layers in canonical DEC-074 order produce identical key and pixels, and hit cache.
    let canonical = node
        .prepare(
            ToneInputs::from_n15(source),
            &[
                tone_edit(Some(face), Some(&redness)),
                tone_edit(Some(face), Some(&even)),
                tone_edit(Some(face), Some(&tone)),
            ],
        )
        .unwrap();
    assert_eq!(reads.load(Relaxed), reads_after_first, "full cache hit");
    assert_eq!(scrambled.key(), canonical.key());
    let full = canonical.render(region(0)).unwrap();
    assert_eq!(scrambled.render(region(0)).unwrap(), full);

    // Changing only tone preset/amount reuses all cached stats (0 upstream RGB reads).
    let before_tone_change = reads.load(Relaxed);
    let alt_tone = node
        .prepare(
            ToneInputs::from_n15(source),
            &[
                tone_edit(Some(face), Some(&redness)),
                tone_edit(Some(face), Some(&even)),
                tone_edit(Some(face), Some(&tone_alt)),
            ],
        )
        .unwrap();
    assert_eq!(
        reads.load(Relaxed),
        before_tone_change,
        "tone preset/amount change reuses cached ROI"
    );
    assert_ne!(alt_tone.key(), canonical.key());

    // Changing redness amount reuses redness base cache, but invalidates downstream even/tone.
    let before_red_change = reads.load(Relaxed);
    let changed_red = node
        .prepare(
            ToneInputs::from_n15(source),
            &[
                tone_edit(Some(face), Some(&redness_low)),
                tone_edit(Some(face), Some(&even)),
                tone_edit(Some(face), Some(&tone)),
            ],
        )
        .unwrap();
    assert!(
        reads.load(Relaxed) > before_red_change,
        "downstream layers must re-prepare when upstream redness changes"
    );
    assert_ne!(changed_red.key(), canonical.key());

    // Changing only even strengths on the same input hits even cache (0 reads for even alone).
    let even_only_node = ToneNode::default();
    let reads_before_even = reads.load(Relaxed);
    let e1 = even_only_node
        .prepare(
            ToneInputs::from_n15(source),
            &[tone_edit(Some(face), Some(&even))],
        )
        .unwrap();
    let reads_after_e1 = reads.load(Relaxed);
    assert!(reads_after_e1 > reads_before_even);
    let e2 = even_only_node
        .prepare(
            ToneInputs::from_n15(source),
            &[tone_edit(Some(face), Some(&even_low))],
        )
        .unwrap();
    assert_eq!(
        reads.load(Relaxed),
        reads_after_e1,
        "even strength change reuses ChromaBands & SkinColorStats"
    );
    assert_ne!(e1.key(), e2.key());

    // Tile vs full ΔE00 max ≤ 0.1 across 4 quadrants splitting the face and body.
    let mt = Mt0::new().unwrap();
    let mut max_tile_de = 0.0_f64;
    for (tx, ty) in [(0, 0), (W / 2, 0), (0, H / 2), (W / 2, H / 2)] {
        let tile_r = RenderRegion {
            level: 0,
            x: tx,
            y: ty,
            w: W / 2,
            h: H / 2,
        };
        let tile = canonical.render(tile_r).unwrap();
        for row in 0..tile_r.h {
            for col in 0..tile_r.w {
                let a = tile[(row * tile_r.w + col) as usize];
                let b = full[((ty + row) * W + (tx + col)) as usize];
                max_tile_de = max_tile_de.max(delta_e_2000(mt.mt1(a), mt.mt1(b)));
            }
        }
    }
    assert!(max_tile_de <= 0.1, "tile vs full ΔE00 max {max_tile_de}");

    // Preview (L1) vs box-downsampled export (L0) ΔE00 p95 ≤ 1.0.
    let preview = canonical.render(region(1)).unwrap();
    let mut preview_labs = Vec::new();
    let mut export_labs = Vec::new();
    for y in 0..(H / 2) as usize {
        for x in 0..(W / 2) as usize {
            let i = 2 * (y * W as usize + x);
            let quad = [i, i + 1, i + W as usize, i + W as usize + 1].map(|k| full[k]);
            let avg = std::array::from_fn(|c| quad.iter().map(|p| p[c]).sum::<f32>() / 4.0);
            export_labs.push(mt.mt1(avg));
            preview_labs.push(mt.mt1(preview[y * (W / 2) as usize + x]));
        }
    }
    let stats = image_stats(&export_labs, &preview_labs, None);
    eprintln!(
        "TC-INT-SKIN-072: tile max ΔE00 = {max_tile_de:.6}; preview vs export p95 = {:.6}",
        stats.p95
    );
    assert!(stats.p95 <= 1.0, "preview vs export ΔE00 p95 {}", stats.p95);

    // DEC-074 full chain with R01 in the middle: redness -> even -> skin_smooth -> skin_tone.
    let pre = node
        .prepare_pre_smooth(
            ToneInputs::from_n15(source),
            &[
                tone_edit(Some(face), Some(&tone)),
                tone_edit(Some(face), Some(&even)),
                tone_edit(Some(face), Some(&redness)),
            ],
        )
        .unwrap();
    let read_pre = |r| pre.render(r);
    let smooth_layer = SkinLayer::SkinSmooth(Some(SkinSmoothParams {
        mode: SkinMode::Freqsep,
        amount: 45,
        texture: 75,
        dnb: 20,
        ..Default::default()
    }));
    let skin_node = SkinNode::default();
    let smoothed = skin_node
        .prepare(
            SkinInputs {
                input_key: pre.key(),
                read_rgb: &read_pre,
                ..source
            },
            &[SkinEdit {
                layer: &smooth_layer,
                target: SkinTarget::Face(face),
                canonical_roi: FRAME,
                opacity: 100,
                enabled: true,
                automatic: false,
            }],
        )
        .unwrap();
    assert!(matches!(smoothed.statuses()[0], SkinStatus::Applied { .. }));
    let read_smoothed = |r| Ok(smoothed.render(r, false)?.pixels);
    let post = node
        .prepare_post_smooth(
            ToneInputs {
                source: SkinInputs {
                    input_key: smoothed.key(),
                    read_rgb: &read_smoothed,
                    ..source
                },
                n15_input: Some(source),
                max_delta_l: 8.0,
            },
            &[
                tone_edit(Some(face), Some(&tone)),
                tone_edit(Some(face), Some(&even)),
                tone_edit(Some(face), Some(&redness)),
            ],
        )
        .unwrap();
    let chained_metrics = post.measure_face(face, FRAME).unwrap().unwrap();
    assert_eq!(chained_metrics.tone_preset.as_deref(), Some("cream"));
    assert!(chained_metrics.tone_amount > 0);
    assert!(chained_metrics.face_neck_de.is_some());
}

// TC-INT-SKIN-072
#[test]
fn large_frame_shares_canonical_reduced_stats_across_preview_and_export_tiles() {
    let (lw, lh) = (2400u32, 1200u32);
    let large_roi = Roi {
        x: 0,
        y: 0,
        w: lw,
        h: lh,
    };
    let ok = OklabWork::new().unwrap();
    let face = make_face(11, 1200.0, 520.0, 600.0, [lw, lh]);
    let face_mask = plane_from_fn(240, 120, 1.0, |x, y| {
        let dx = (x as f32 + 0.5 - 120.0) / 28.0;
        let dy = (y as f32 + 0.5 - 52.0) / 30.0;
        u8::from(dx * dx + dy * dy <= 1.0) * 255
    });
    let grid = Grid { w: lw, h: lh };
    let analysis = FeatureAnalysis {
        key: [77; 32],
        source_size_l0: [lw, lh],
        coords: Arc::new(Grid { w: lw, h: lh }),
        guide: Arc::new(Grid { w: lw, h: lh }),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [0; 32],
            mask_w: 240,
            mask_h: 120,
            global: BTreeMap::default(),
            faces: vec![FaceMasks {
                face_id: face.face_id,
                planes: BTreeMap::from([(MaskClass::FaceSkin, face_mask)]),
            }],
            face_owner: None,
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    };
    let levels = std::sync::Mutex::new(Vec::new());
    let scene = |r: RenderRegion| -> Vec<[f32; 3]> {
        let step = (1u32 << r.level) as f32;
        (r.y..r.y + r.h)
            .flat_map(|y| {
                let yf = (y as f32 + 0.5) * step;
                (r.x..r.x + r.w).map(move |x| {
                    let xf = (x as f32 + 0.5) * step;
                    let wave = 0.008
                        * f64::from((xf * std::f32::consts::TAU / 180.0).sin())
                        * f64::from((yf * std::f32::consts::TAU / 180.0).cos());
                    ok.to_work([0.68, 0.055 + wave, 0.065 - wave])
                        .map(|v| v as f32)
                })
            })
            .collect()
    };
    let read_rgb = |r: RenderRegion| {
        levels.lock().unwrap().push(r.level);
        Ok(scene(r))
    };
    let cancel = CancellationToken::new();
    let source = SkinInputs {
        frame: [lw, lh],
        input_key: CacheKey([78; 32]),
        analysis: Some(&analysis),
        coords: &grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };
    let even = ToneLayer::Even(SkinEvenParams {
        amount: 70,
        keep_flush: 40,
        body_match: 0,
    });
    let tone = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::WarmWhite,
        amount: 60,
        apply_to: ApplyTo::FaceOnly,
    });
    let edits = [&even, &tone].map(|layer| ToneEdit {
        layer: Some(layer),
        face: Some(&face),
        canonical_roi: large_roi,
        opacity: 100,
        enabled: true,
        automatic: false,
    });
    let node = ToneNode::default();
    let prepared = node.prepare(ToneInputs::from_n15(source), &edits).unwrap();
    // 2400 px -> canonical_region picks L1 (1200 >= 1024), never reads L0 during prepare.
    let prepare_levels = levels.lock().unwrap().clone();
    assert!(!prepare_levels.is_empty());
    assert!(
        prepare_levels.iter().all(|&l| l == 1),
        "expected L1 canonical reads only, got {prepare_levels:?}"
    );

    let full_window = RenderRegion {
        level: 0,
        x: 900,
        y: 260,
        w: 600,
        h: 520,
    };
    let full = prepared.render(full_window).unwrap();
    let left_tile = prepared
        .render(RenderRegion {
            w: 300,
            ..full_window
        })
        .unwrap();
    let right_tile = prepared
        .render(RenderRegion {
            x: 1200,
            w: 300,
            ..full_window
        })
        .unwrap();
    let mt = Mt0::new().unwrap();
    let mut max_tile_de = 0.0_f64;
    for y in 0..full_window.h as usize {
        for x in 0..full_window.w as usize {
            let tile_px = if x < 300 {
                left_tile[y * 300 + x]
            } else {
                right_tile[y * 300 + (x - 300)]
            };
            max_tile_de = max_tile_de.max(delta_e_2000(
                mt.mt1(tile_px),
                mt.mt1(full[y * full_window.w as usize + x]),
            ));
        }
    }
    assert!(max_tile_de <= 0.1, "large tile max ΔE00 {max_tile_de}");

    let preview_window = RenderRegion {
        level: 1,
        x: 450,
        y: 130,
        w: 300,
        h: 260,
    };
    let preview = prepared.render(preview_window).unwrap();
    let (mut exp_labs, mut prev_labs) = (Vec::new(), Vec::new());
    for y in 0..preview_window.h as usize {
        for x in 0..preview_window.w as usize {
            let i = 2 * (y * full_window.w as usize + x);
            let quad = [
                i,
                i + 1,
                i + full_window.w as usize,
                i + full_window.w as usize + 1,
            ]
            .map(|k| full[k]);
            let avg = std::array::from_fn(|c| quad.iter().map(|p| p[c]).sum::<f32>() / 4.0);
            exp_labs.push(mt.mt1(avg));
            prev_labs.push(mt.mt1(preview[y * preview_window.w as usize + x]));
        }
    }
    let stats = image_stats(&exp_labs, &prev_labs, None);
    eprintln!(
        "TC-INT-SKIN-072 2400px: tile max ΔE00 = {max_tile_de:.6}; preview vs export p95 = {:.6}",
        stats.p95
    );
    assert!(
        stats.p95 <= 1.0,
        "2400px preview vs export p95 {}",
        stats.p95
    );
}

fn block_on_simple<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(val) = future.as_mut().poll(&mut cx) {
            return val;
        }
        std::thread::yield_now();
    }
}

// TC-INT-SKIN-072
#[test]
fn gpu_node_pass_matches_cpu_within_de00_p99_005() {
    let Ok((adapter, _)) = acquire_adapter(&SelftestConfig::default()) else {
        eprintln!("SKIP TC-INT-SKIN-072 GPU parity: no compute adapter");
        return;
    };
    let (device, queue) =
        block_on_simple(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let passes = RetouchTone::new(&device);

    let ok = OklabWork::new().unwrap();
    let (analysis, faces) = build_analysis(SceneCfg::default());
    let face = &faces[0];
    let cancel = CancellationToken::new();
    let read_rgb = |r| Ok(render_scene(&ok, r));
    let grid = Grid { w: W, h: H };
    let source = SkinInputs {
        frame: [W, H],
        input_key: CacheKey([29; 32]),
        analysis: Some(&analysis),
        coords: &grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };

    let redness = ToneLayer::Redness(SkinRednessParams {
        amount: 90,
        keep_flush: 40,
    });
    let even = ToneLayer::Even(SkinEvenParams {
        amount: 70,
        keep_flush: 40,
        body_match: 80,
    });
    let tone = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::WarmWhite,
        amount: 80,
        apply_to: ApplyTo::AllSkin,
    });
    let node = ToneNode::default();
    let prepared = node
        .prepare(
            ToneInputs::from_n15(source),
            &[
                tone_edit(Some(face), Some(&redness)),
                tone_edit(Some(face), Some(&even)),
                tone_edit(Some(face), Some(&tone)),
            ],
        )
        .unwrap();

    let full_r = region(0);
    let cpu = prepared.render(full_r).unwrap();
    let n15_rgba: Vec<[f32; 4]> = render_scene(&ok, full_r)
        .into_iter()
        .map(|[r, g, b]| [r, g, b, 1.0])
        .collect();
    let input_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("n15 input"),
        contents: bytemuck::cast_slice(&n15_rgba),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let out_buf = prepared
        .encode_gpu(
            &passes,
            &device,
            &mut encoder,
            &input_buf,
            &input_buf,
            full_r,
        )
        .unwrap();
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: out_buf.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_buffer_to_buffer(&out_buf, 0, &staging, 0, out_buf.size());
    queue.submit([encoder.finish()]);
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    rx.recv_timeout(std::time::Duration::from_secs(10))
        .unwrap()
        .unwrap();
    let gpu: Vec<[f32; 4]> = bytemuck::cast_slice(&slice.get_mapped_range().unwrap()).to_vec();

    let mt = Mt0::new().unwrap();
    let cpu_labs: Vec<_> = cpu.iter().map(|&p| mt.mt1(p)).collect();
    let gpu_labs: Vec<_> = gpu.iter().map(|&[r, g, b, _]| mt.mt1([r, g, b])).collect();
    let stats = image_stats(&cpu_labs, &gpu_labs, None);
    eprintln!(
        "TC-INT-SKIN-072 N15 GPU vs CPU: ΔE00 p99 = {:.6}, max = {:.6}",
        stats.p99, stats.max
    );
    assert!(stats.p99 <= 0.05, "GPU vs CPU p99 {}", stats.p99);
}

// TC-INT-SKIN-073
#[test]
fn skips_ineligible_faces_handles_basic_multiface_protect_and_legacy() {
    let ok = OklabWork::new().unwrap();
    let cancel = CancellationToken::new();
    let read_rgb = |r| Ok(render_scene(&ok, r));
    let grid = Grid { w: W, h: H };
    let original = render_scene(&ok, region(0));
    let node = ToneNode::default();

    let tone_all = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::CoolWhite,
        amount: 80,
        apply_to: ApplyTo::AllSkin,
    });
    let even_body = ToneLayer::Even(SkinEvenParams {
        amount: 60,
        keep_flush: 40,
        body_match: 100,
    });

    // 1. Face too small (< 64 px), low_confidence auto vs manual, and Capability::None.
    let (low_analysis, low_faces) = build_analysis(SceneCfg {
        face_conf: 0.2,
        ..Default::default()
    });
    let low_face = &low_faces[0];
    let mut small_face = low_face.clone();
    small_face.face_w_px = 50.0;
    let low_src = SkinInputs {
        frame: [W, H],
        input_key: CacheKey([31; 32]),
        analysis: Some(&low_analysis),
        coords: &grid,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };
    let auto_skip = node
        .prepare(
            ToneInputs::from_n15(low_src),
            &[
                ToneEdit {
                    automatic: true,
                    ..tone_edit(Some(low_face), Some(&tone_all))
                },
                ToneEdit {
                    automatic: true,
                    ..tone_edit(Some(&small_face), Some(&tone_all))
                },
            ],
        )
        .unwrap();
    assert_eq!(
        auto_skip.statuses(),
        &[
            ToneStatus::Skipped(SkinSkip::AiLowConfidence),
            ToneStatus::Skipped(SkinSkip::FaceTooSmall),
        ]
    );
    assert_eq!(auto_skip.key(), low_src.input_key);
    assert_eq!(auto_skip.render(region(0)).unwrap(), original);

    // Manual edit on low_confidence face is allowed with low_confidence = true.
    let manual_low = node
        .prepare(
            ToneInputs::from_n15(low_src),
            &[tone_edit(Some(low_face), Some(&tone_all))],
        )
        .unwrap();
    assert!(matches!(
        manual_low.statuses()[0],
        ToneStatus::Applied {
            low_confidence: true,
            ..
        }
    ));

    // Capability::None skips all R03 layers.
    let (none_analysis, none_faces) = build_analysis(SceneCfg {
        capability: Capability::None,
        ..Default::default()
    });
    let none_src = SkinInputs {
        analysis: Some(&none_analysis),
        ..low_src
    };
    let none_prep = node
        .prepare(
            ToneInputs::from_n15(none_src),
            &[tone_edit(Some(&none_faces[0]), Some(&tone_all))],
        )
        .unwrap();
    assert_eq!(
        none_prep.statuses(),
        &[ToneStatus::Skipped(SkinSkip::NoFace)]
    );
    assert_eq!(none_prep.render(region(0)).unwrap(), original);

    // 2. Basic capability: all_skin falls back to face_only + body_mask_unavailable,
    // body_match has effective 0, and face_neck_de is None.
    let (basic_analysis, basic_faces) = build_analysis(SceneCfg {
        capability: Capability::Basic,
        body_conf: Some(1.0),
        neck_conf: Some(1.0),
        ..Default::default()
    });
    let basic_face = &basic_faces[0];
    let basic_src = SkinInputs {
        analysis: Some(&basic_analysis),
        ..low_src
    };
    let basic_prep = node
        .prepare(
            ToneInputs::from_n15(basic_src),
            &[
                tone_edit(Some(basic_face), Some(&even_body)),
                tone_edit(Some(basic_face), Some(&tone_all)),
            ],
        )
        .unwrap();
    assert!(matches!(
        basic_prep.statuses()[0],
        ToneStatus::Applied {
            body_mask_unavailable: true,
            ..
        }
    ));
    assert!(matches!(
        basic_prep.statuses()[1],
        ToneStatus::Applied {
            body_mask_unavailable: true,
            ..
        }
    ));
    let basic_out = basic_prep.render(region(0)).unwrap();
    let body_px = (200 * W + 160) as usize;
    let face_px = (80 * W + 160) as usize;
    let lip_px = ((80 + 30) * W + 160) as usize;
    assert_eq!(
        basic_out[body_px], original[body_px],
        "Basic leaves body untouched"
    );
    assert_ne!(basic_out[face_px], original[face_px], "Basic edits face");
    assert_eq!(
        basic_out[lip_px], original[lip_px],
        "Protect keeps lips bit-identical"
    );
    let basic_metrics = basic_prep.measure_face(basic_face, FRAME).unwrap().unwrap();
    assert!(
        basic_metrics.face_neck_de.is_none(),
        "Basic has no neck ΔE00"
    );

    // 2b. Reduced capability with low-confidence BodySkin or missing/low-confidence Neck.
    for (body_conf, neck_conf, expect_neck_de) in [
        (Some(0.2), Some(1.0), true),
        (None, Some(1.0), true),
        (Some(1.0), Some(0.2), false),
        (Some(1.0), None, false),
    ] {
        let (reduced_analysis, reduced_faces) = build_analysis(SceneCfg {
            capability: Capability::Reduced,
            body_conf,
            neck_conf,
            ..Default::default()
        });
        let reduced_src = SkinInputs {
            analysis: Some(&reduced_analysis),
            ..low_src
        };
        let reduced_prep = node
            .prepare(
                ToneInputs::from_n15(reduced_src),
                &[
                    tone_edit(Some(&reduced_faces[0]), Some(&even_body)),
                    tone_edit(Some(&reduced_faces[0]), Some(&tone_all)),
                ],
            )
            .unwrap();
        let body_unavail_even = matches!(
            reduced_prep.statuses()[0],
            ToneStatus::Applied {
                body_mask_unavailable: true,
                ..
            }
        );
        let body_unavail_tone = matches!(
            reduced_prep.statuses()[1],
            ToneStatus::Applied {
                body_mask_unavailable: true,
                ..
            }
        );
        assert!(
            body_unavail_even,
            "body_conf={body_conf:?} neck_conf={neck_conf:?}"
        );
        if body_conf.is_none_or(|c| c < 0.6) {
            assert!(body_unavail_tone);
            assert_eq!(
                reduced_prep.render(region(0)).unwrap()[body_px],
                original[body_px]
            );
        }
        let metrics = reduced_prep
            .measure_face(&reduced_faces[0], FRAME)
            .unwrap()
            .unwrap();
        assert_eq!(metrics.face_neck_de.is_some(), expect_neck_de);
    }

    // 3. Multi-face: face_owner isolates faces; global body_skin is NOT used;
    // per-face reliable Neck still reports face_neck_de.
    let (multi_analysis, multi_faces) = build_analysis(SceneCfg {
        two_faces: true,
        ..Default::default()
    });
    let multi_src = SkinInputs {
        analysis: Some(&multi_analysis),
        ..low_src
    };
    let multi_prep = node
        .prepare(
            ToneInputs::from_n15(multi_src),
            &[
                tone_edit(Some(&multi_faces[0]), Some(&even_body)),
                tone_edit(Some(&multi_faces[0]), Some(&tone_all)),
            ],
        )
        .unwrap();
    assert!(matches!(
        multi_prep.statuses()[0],
        ToneStatus::Applied {
            body_mask_unavailable: true,
            ..
        }
    ));
    assert!(matches!(
        multi_prep.statuses()[1],
        ToneStatus::Applied {
            body_mask_unavailable: true,
            ..
        }
    ));
    let multi_out = multi_prep.render(region(0)).unwrap();
    let left_px = (80 * W + 95) as usize;
    let right_px = (80 * W + 225) as usize;
    assert_ne!(multi_out[left_px], original[left_px], "face 1 edited");
    assert_eq!(multi_out[right_px], original[right_px], "face 2 untouched");
    assert_eq!(
        multi_out[body_px], original[body_px],
        "multi-face skips global body"
    );
    let multi_metrics = multi_prep
        .measure_face(&multi_faces[0], FRAME)
        .unwrap()
        .unwrap();
    assert!(
        multi_metrics.face_neck_de.is_some(),
        "per-face reliable Neck still reports face_neck_de"
    );

    // 4. Legacy layers (undecodable / missing face_ref) render identity and keep key.
    let legacy_json = json!({
        "id": "legacy-1",
        "type": "skin_tone",
        "params": { "preset": "cool_white", "amount": 50 }
    });
    let decoded = decode_layer(&legacy_json).unwrap();
    assert!(decoded.is_none());
    let (ok_analysis, ok_faces) = build_analysis(SceneCfg::default());
    let ok_src = SkinInputs {
        analysis: Some(&ok_analysis),
        ..low_src
    };
    let legacy_prep = node
        .prepare(
            ToneInputs::from_n15(ok_src),
            &[
                tone_edit(Some(&ok_faces[0]), decoded.as_ref()),
                tone_edit(None, Some(&tone_all)),
            ],
        )
        .unwrap();
    assert_eq!(
        legacy_prep.statuses(),
        &[ToneStatus::Legacy, ToneStatus::Skipped(SkinSkip::NoFace)]
    );
    assert_eq!(legacy_prep.key(), ok_src.input_key);
    assert_eq!(legacy_prep.render(region(0)).unwrap(), original);

    // 5. Validation & cancellation.
    let invalid = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::CoolWhite,
        amount: 101,
        apply_to: ApplyTo::AllSkin,
    });
    assert!(
        node.prepare(
            ToneInputs::from_n15(ok_src),
            &[tone_edit(Some(&ok_faces[0]), Some(&invalid))]
        )
        .is_err()
    );
    cancel.cancel();
    assert!(matches!(
        node.prepare(
            ToneInputs::from_n15(ok_src),
            &[tone_edit(Some(&ok_faces[0]), Some(&tone_all))]
        ),
        Err(SkinError::Cancelled)
    ));
}
