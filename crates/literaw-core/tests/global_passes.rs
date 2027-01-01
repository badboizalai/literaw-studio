//! SPEC-P11 T-P11-12 — shared L3 data and full-image sampling.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::unwrap_used
)]

use std::sync::Arc;

use literaw_color::measure::{Mt0, delta_e_2000};
use literaw_core::graph::{
    AdapterClass, CacheKey, ExecError, ExecRequest, NodeId, Quality, RenderCtx, Roi,
    default_registry,
};
use literaw_core::params::DevelopParams;
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use literaw_core::tiles::global::{GlobalData, GlobalPasses};
use literaw_core::tiles::plan_tiles;
use tokio_util::sync::CancellationToken;

const TONE: NodeId = NodeId("N08");
const PRESENCE: NodeId = NodeId("N10");

fn context() -> RenderCtx {
    RenderCtx {
        source_fast_hash: "synthetic".into(),
        decoder_version: "test".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    }
}

fn uv(x: u32, y: u32, w: u32, h: u32) -> [f64; 2] {
    [
        (f64::from(x) + 0.5) / f64::from(w),
        (f64::from(y) + 0.5) / f64::from(h),
    ]
}

// TC-GOLD-PYR-001 (b), synthetic 24/61 MP coverage of the shared-pass contract.
#[test]
fn full_preview_and_export_tiles_sample_the_same_l3_field() {
    let params = DevelopParams::default();
    let ctx = context();
    let cancel = CancellationToken::new();
    let mt = Mt0::new().unwrap();
    for (w, h) in [(6001, 3999), (9504, 6336)] {
        let mut pyramid = PreviewPyramid::new(w, h);
        let (lw, lh) = pyramid.dims(3);
        let affine =
            |[u, v]: [f64; 2]| [(0.15 + u * 0.4) as f32, (0.2 + v * 0.3) as f32, 0.35, 1.0];
        let l3 = LinearImage {
            w: lw,
            h: lh,
            data: (0..lh)
                .flat_map(|y| (0..lw).map(move |x| affine(uv(x, y, lw, lh))))
                .collect(),
        };
        pyramid.build_from(3, &l3).unwrap();
        let key = CacheKey([1; 32]);
        let mut passes = GlobalPasses::default();
        let mut req = ExecRequest {
            params: &params,
            ctx: &ctx,
            session: "preview-export",
            roi: Roi { x: 0, y: 0, w, h },
            level: 0,
            quality: Quality::Export,
            cancel: &cancel,
        };
        let full = passes
            .compute(&req, TONE, key, &pyramid, |image| {
                assert!(std::ptr::eq(image, pyramid.level(3).unwrap()));
                Ok((vec![image.clone()], vec![0.35]))
            })
            .unwrap();

        let mut deltas = Vec::new();
        for size in [512, 1024] {
            for tile in plan_tiles(w, h, size, 0).1 {
                req.roi = tile.core;
                let tiled = passes
                    .compute(&req, TONE, key, &pyramid, |_| panic!("tile rebuilt L3"))
                    .unwrap();
                assert!(Arc::ptr_eq(&full, &tiled));
                // Check the first and last pixels of each tile, including both sides of seams.
                for x in [tile.core.x, tile.core.x + tile.core.w - 1] {
                    for y in [tile.core.y, tile.core.y + tile.core.h - 1] {
                        let pos = uv(x, y, w, h);
                        let output = tiled.sample(0, pos).unwrap();
                        assert_eq!(Some(output), full.sample(0, pos));
                        let expected = affine([
                            pos[0].clamp(0.5 / f64::from(lw), 1.0 - 0.5 / f64::from(lw)),
                            pos[1].clamp(0.5 / f64::from(lh), 1.0 - 0.5 / f64::from(lh)),
                        ]);
                        let rgb = |p: [f32; 4]| [p[0], p[1], p[2]];
                        deltas.push(delta_e_2000(mt.mt1(rgb(output)), mt.mt1(rgb(expected))));
                        for (a, b) in output.into_iter().zip(expected) {
                            assert!(((a * 65535.0).round() - (b * 65535.0).round()).abs() <= 1.0);
                        }
                    }
                }
            }
        }
        deltas.sort_by(f64::total_cmp);
        let p99 = deltas[(99 * deltas.len()).div_ceil(100) - 1];
        eprintln!(
            "{w}x{h}: {} boundary samples, ΔE00 p99 = {p99:.8}",
            deltas.len()
        );
        assert!(p99 <= 0.3);

        let mut monitor = ctx.clone();
        monitor.display_profile = Some([42; 16]);
        req.ctx = &monitor;
        for level in 0..=4 {
            req.level = level;
            req.quality = Quality::Interactive;
            let (w, h) = pyramid.dims(level);
            req.roi = Roi { x: 0, y: 0, w, h };
            let preview = passes
                .compute(&req, TONE, key, &pyramid, |_| panic!("preview rebuilt L3"))
                .unwrap();
            assert!(Arc::ptr_eq(&full, &preview));
            assert_eq!(preview.stats, [0.35]);
        }
    }
}

// TC-GOLD-PYR-001 (b) — relevant sections and the actual L3 upstream key invalidate independently.
#[test]
fn cache_uses_registry_sections_and_l3_input_key() {
    let mut pyramid = PreviewPyramid::new(9, 11);
    pyramid
        .build_from(
            3,
            &LinearImage {
                w: 2,
                h: 2,
                data: vec![[0.5; 4]; 4],
            },
        )
        .unwrap();
    let params = DevelopParams::default();
    let ctx = context();
    let cancel = CancellationToken::new();
    let mut req = ExecRequest {
        params: &params,
        ctx: &ctx,
        session: "test",
        roi: Roi {
            x: 0,
            y: 0,
            w: 9,
            h: 11,
        },
        level: 0,
        quality: Quality::Settled,
        cancel: &cancel,
    };
    let mut passes = GlobalPasses::default();
    let key = CacheKey([0; 32]);
    let prepare = |image: &LinearImage| Ok((vec![image.clone()], vec![]));
    assert!(default_registry().get(TONE).unwrap().is_global());
    assert!(default_registry().get(PRESENCE).unwrap().is_global());

    let tone = passes.compute(&req, TONE, key, &pyramid, prepare).unwrap();
    let presence = passes
        .compute(&req, PRESENCE, key, &pyramid, prepare)
        .unwrap();

    let mut edited = params.clone();
    edited.presence.dehaze = 20;
    req.params = &edited;
    let cached = passes
        .compute(&req, TONE, key, &pyramid, |_| panic!("tone miss"))
        .unwrap();
    assert!(Arc::ptr_eq(&tone, &cached));
    let updated = passes
        .compute(&req, PRESENCE, key, &pyramid, prepare)
        .unwrap();
    assert_ne!(updated.key, presence.key);

    let mut retuned = edited.clone();
    retuned.tone.shadows = 30;
    req.params = &retuned;
    let updated = passes.compute(&req, TONE, key, &pyramid, prepare).unwrap();
    assert_ne!(updated.key, tone.key);

    let refined = CacheKey([9; 32]);
    assert!(matches!(
        passes.compute(&req, TONE, refined, &pyramid, |_| Err(
            ExecError::DeviceLost
        )),
        Err(ExecError::DeviceLost)
    ));
    let cached = passes
        .compute(&req, TONE, key, &pyramid, |_| {
            panic!("failed pass replaced hit")
        })
        .unwrap();
    assert!(Arc::ptr_eq(&updated, &cached));
    let rebuilt = passes
        .compute(&req, TONE, refined, &pyramid, prepare)
        .unwrap();
    assert_ne!(rebuilt.key, updated.key);
    assert!(
        passes
            .compute(&req, NodeId("N09"), key, &pyramid, |_| panic!(
                "local pass ran"
            ))
            .is_err()
    );
}

// TC-GOLD-PYR-001 (b) — independent sampler check at texel centers, interior and edges.
#[test]
fn normalized_bilinear_matches_pixel_centers_and_clamps_image_edges() {
    let data = GlobalData {
        key: CacheKey([0; 32]),
        textures: vec![LinearImage {
            w: 2,
            h: 2,
            data: vec![[0.0; 4], [2.0; 4], [6.0; 4], [12.0; 4]],
        }],
        stats: vec![],
    };
    assert_eq!(data.sample(0, [0.25, 0.75]), Some([6.0; 4]));
    assert_eq!(data.sample(0, [0.5, 0.5]), Some([5.0; 4]));
    assert_eq!(data.sample(0, [0.375, 0.625]), Some([5.75; 4]));
    assert_eq!(data.sample(0, [-0.1, 1.0]), Some([6.0; 4]));
    assert!(data.sample(0, [f64::NAN, 0.0]).is_none());
    assert!(data.sample(1, [0.5, 0.5]).is_none());
}

// TC-INT-FX-002 — N16 is a global node; its L3 light pass takes N15 L3 (not raw pyramid),
// hits across ROI/level/quality/display-profile/grain/vignette, and misses when upstream N15 L3,
// view long edge D_V, or light params change.
#[test]
fn n16_global_pass_hits_across_roi_and_misses_on_upstream_or_view_change() {
    use literaw_core::nodes::effects::global::{N16, prepare_n16_light, prepare_n16_light_lazy};
    use literaw_core::params::GlowMode;

    assert!(default_registry().get(N16).unwrap().is_global());

    let (w, h) = (320, 240);
    let (lw, lh) = (w / 8, h / 8);
    let mut l3_n15 = LinearImage {
        w: lw,
        h: lh,
        data: vec![[0.05, 0.05, 0.05, 1.0]; (lw * lh) as usize],
    };
    l3_n15.data[(lh as usize / 2) * lw as usize + (lw as usize / 2)] = [6.0, 6.0, 6.0, 1.0];

    let ctx = context();
    let cancel = CancellationToken::new();
    let mut passes = GlobalPasses::<LinearImage>::default();
    let n15_key = CacheKey([7; 32]);
    let view_size = (w, h);

    let neutral = DevelopParams::default();
    let mut req = ExecRequest {
        params: &neutral,
        ctx: &ctx,
        session: "n16-global",
        roi: Roi { x: 0, y: 0, w, h },
        level: 0,
        quality: Quality::Export,
        cancel: &cancel,
    };
    let prepare = |passes: &mut GlobalPasses<LinearImage>, req: &ExecRequest<'_>, key, size| {
        prepare_n16_light(passes, req, key, &l3_n15, size).unwrap()
    };
    assert!(prepare(&mut passes, &req, n15_key, view_size).is_none());

    let mut params = neutral.clone();
    params.effects.glow.amount = 60;
    params.effects.glow.radius = 30;
    params.effects.glow.threshold = 70;
    params.effects.halation.amount = 70;
    params.effects.halation.radius = 40;
    req.params = &params;

    let full = prepare(&mut passes, &req, n15_key, view_size).unwrap();
    assert_eq!(full.textures.len(), 2);

    // Cache HIT across different ROIs (tiles), levels, qualities, display profiles,
    // and non-light N16 params (grain / vignette).
    let mut monitor = ctx.clone();
    monitor.display_profile = Some([99; 16]);
    let mut with_pixel_fx = params.clone();
    with_pixel_fx.effects.grain.amount = 45;
    with_pixel_fx.effects.vignette.amount = -30;
    let tile = Roi {
        x: 64,
        y: 32,
        w: 128,
        h: 128,
    };
    let preview = Roi {
        x: 0,
        y: 0,
        w: w / 4,
        h: h / 4,
    };
    for (tile_roi, level, quality, p, c) in [
        (tile, 0, Quality::Export, &params, &ctx),
        (preview, 2, Quality::Interactive, &params, &monitor),
        (req.roi, 1, Quality::Settled, &with_pixel_fx, &monitor),
    ] {
        req.roi = tile_roi;
        req.level = level;
        req.quality = quality;
        req.params = p;
        req.ctx = c;
        let hit = prepare_n16_light_lazy(&mut passes, &req, n15_key, (lw, lh), view_size, || {
            panic!("must hit GlobalPasses cache")
        })
        .unwrap()
        .unwrap();
        assert!(Arc::ptr_eq(&full, &hit));
        let sample_uv = uv(160, 120, w, h);
        assert_eq!(hit.sample(0, sample_uv), full.sample(0, sample_uv));
        assert_eq!(hit.sample(1, sample_uv), full.sample(1, sample_uv));
    }

    req.params = &params;
    req.ctx = &ctx;
    let upstream_changed = CacheKey([8; 32]);
    let after_upstream = prepare(&mut passes, &req, upstream_changed, view_size).unwrap();
    assert_ne!(after_upstream.key, full.key);

    let cropped_view = (200, 150);
    let after_crop = prepare(&mut passes, &req, upstream_changed, cropped_view).unwrap();
    assert_ne!(after_crop.key, after_upstream.key);

    let mut orton = params.clone();
    orton.effects.glow.mode = GlowMode::Orton;
    req.params = &orton;
    let after_mode = prepare(&mut passes, &req, upstream_changed, cropped_view).unwrap();
    assert_ne!(after_mode.key, after_crop.key);
}
