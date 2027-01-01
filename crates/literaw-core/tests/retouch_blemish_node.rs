//! Saved blemish layers through the N15 CPU preparation and tile entry points.
#![allow(clippy::cast_precision_loss, clippy::unwrap_used)]

use std::cell::Cell;

use literaw_color::measure::{Mt0, delta_e_2000};
use literaw_core::{
    graph::{CacheKey, Roi},
    nodes::retouch::blemish::{BlemishInput, BlemishNode, PreparedBlemish},
};
use literaw_retouch::{
    blemish::{
        BlemishKind, BlemishLayerParams, BlemishSpot, SpotSource, apply::apply_spot,
        source::FaceGrid,
    },
    heal::{
        CancelToken, ClassicInpaintParams, CpuHealEngine, HealEngine, HealError, PoissonParams,
        RoiAlpha, RoiImage, SourcePickParams,
    },
};

const W: u32 = 96;
const H: u32 = 80;
const FRAME: Roi = Roi {
    x: 8,
    y: 12,
    w: W,
    h: H,
};
const FRAME_SIZE: [u32; 2] = [116, 108];

fn normalized(x: u32, y: u32) -> SpotSource {
    SpotSource {
        x: ((x + FRAME.x) as f32 + 0.5) / FRAME_SIZE[0] as f32,
        y: ((y + FRAME.y) as f32 + 0.5) / FRAME_SIZE[1] as f32,
    }
}

fn layer() -> BlemishLayerParams {
    let spot = |id: &str, x, src_x| {
        let SpotSource { x, y } = normalized(x, 37);
        BlemishSpot {
            id: id.into(),
            x,
            y,
            r: 0.025,
            kind: BlemishKind::Acne,
            selected: true,
            src: Some(normalized(src_x, 37)),
        }
    };
    BlemishLayerParams {
        amount: 100,
        sensitivity: 50,
        keep_moles: true,
        keep_freckles: true,
        // The disks overlap across x = 48 while their stored sources lie outside it.
        spots: vec![spot("000000000002", 49, 70), spot("000000000001", 46, 24)],
    }
}

struct Scene {
    image: RoiImage,
    support: Vec<f32>,
}

impl Scene {
    fn new() -> Self {
        let px = (0..H)
            .flat_map(|y| {
                (0..W).map(move |x| {
                    let texture = 0.009 * (x as f32 * 2.1 + y as f32 * 1.3).sin();
                    let d = (x as f32 - 47.0).hypot(y as f32 - 37.0);
                    let blemish = 0.05 * (-0.5 * (d / 2.0).powi(2)).exp();
                    let base = 0.24 + texture;
                    [
                        base - blemish,
                        0.86 * base - 1.4 * blemish,
                        0.72 * base - blemish,
                    ]
                })
            })
            .flatten()
            .collect();
        Self {
            image: RoiImage { w: W, h: H, px },
            support: vec![1.0; (W * H) as usize],
        }
    }

    fn input(&self, key: u8) -> BlemishInput<'_> {
        BlemishInput {
            image: &self.image,
            grid: FaceGrid {
                origin: [FRAME.x, FRAME.y],
                size: [W, H],
                frame_size: FRAME_SIZE,
                face_width: 160.0,
            },
            support: &self.support,
            input_key: CacheKey([key; 32]),
        }
    }

    fn pixels(&self, region: Roi) -> Vec<[f32; 3]> {
        (region.y..region.y + region.h)
            .flat_map(|y| {
                (region.x..region.x + region.w).map(move |x| {
                    let i = (3 * ((y - FRAME.y) * W + x - FRAME.x)) as usize;
                    self.image.px[i..i + 3].try_into().unwrap()
                })
            })
            .collect()
    }

    fn render(&self, prepared: &PreparedBlemish<'_>, region: Roi) -> Vec<[f32; 3]> {
        let mut pixels = self.pixels(region);
        prepared.apply(region, &mut pixels).unwrap();
        pixels
    }
}

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

fn delta_e_max(a: &[[f32; 3]], b: &[[f32; 3]]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mt = Mt0::new().unwrap();
    a.iter()
        .zip(b)
        .map(|(&a, &b)| delta_e_2000(mt.lab(a, 1.0), mt.lab(b, 1.0)))
        .fold(0.0, f64::max)
}

fn pixel_at(x: u32, y: u32) -> usize {
    (y * W + x) as usize
}

// TC-INT-BLM-002 (node)
#[test]
fn saved_spots_render_in_id_order_and_match_across_tiles_and_reopen() {
    let scene = Scene::new();
    let node = BlemishNode::default();
    let mut params = layer();
    let prepare = |params: &BlemishLayerParams| {
        node.prepare(scene.input(0), params, 100, true, &CpuHealEngine, &Running)
            .unwrap()
    };
    let before = scene.pixels(FRAME);
    let prepared = prepare(&params);
    let full = scene.render(&prepared, FRAME);
    assert!(
        delta_e_max(&before, &full) > 0.5,
        "fixture must produce a visible heal"
    );
    assert_eq!(
        before[pixel_at(70, 37)].map(f32::to_bits),
        full[pixel_at(70, 37)].map(f32::to_bits)
    );

    // Only the later spot covers this feather pixel. M06 already returns the
    // feathered replacement, so a full-strength layer must reproduce it.
    let input = scene.input(0);
    let patch = apply_spot(
        input.image,
        input.grid,
        input.support,
        &params.spots[0],
        &CpuHealEngine,
        &Running,
    )
    .unwrap()
    .unwrap();
    let [x, y] = [55, 37];
    let patch_index =
        ((FRAME.y + y - patch.origin[1]) * patch.image.w + FRAME.x + x - patch.origin[0]) as usize;
    assert!((0.0..1.0).contains(&patch.alpha.a[patch_index]));
    assert!(patch.alpha.a[patch_index] > 0.0);
    let expected = patch.image.px.as_chunks::<3>().0[patch_index];
    assert_eq!(
        full[pixel_at(x, y)].map(f32::to_bits),
        expected.map(f32::to_bits)
    );

    let affected = prepared.affected_roi().unwrap();
    let affected_pixels = scene.render(&prepared, affected);
    let mut patched = before.clone();
    for row in 0..affected.h {
        let src = (row * affected.w) as usize;
        let dst = ((affected.y - FRAME.y + row) * W + affected.x - FRAME.x) as usize;
        patched[dst..dst + affected.w as usize]
            .copy_from_slice(&affected_pixels[src..src + affected.w as usize]);
    }
    assert_eq!(patched, full);

    let mut tile_error = 0.0_f64;
    for (x, w) in [(0, 48), (48, W - 48)] {
        let tile = Roi {
            x: FRAME.x + x,
            w,
            ..FRAME
        };
        let expected: Vec<_> = full
            .chunks_exact(W as usize)
            .flat_map(|row| row[x as usize..(x + w) as usize].iter().copied())
            .collect();
        tile_error = tile_error.max(delta_e_max(&scene.render(&prepared, tile), &expected));
    }
    assert!(tile_error <= 0.1, "tile vs full ΔE00 max {tile_error}");
    params.spots.reverse();
    assert_eq!(scene.render(&prepare(&params), FRAME), full);

    let saved = serde_json::to_vec(&params).unwrap();
    let restored = serde_json::from_slice(&saved).unwrap();
    let reopened = BlemishNode::default()
        .prepare(
            scene.input(0),
            &restored,
            100,
            true,
            &CpuHealEngine,
            &Running,
        )
        .unwrap();
    assert_eq!(scene.render(&reopened, FRAME), full);

    // At x=48 both disks are opaque. ID 2 must win with its own independently prepared patch.
    let first = params.spots.remove(0);
    let later_only = scene.render(&prepare(&params), FRAME);
    let overlap = pixel_at(48, 37);
    assert_eq!(
        full[overlap].map(f32::to_bits),
        later_only[overlap].map(f32::to_bits)
    );
    params.spots.push(first);
    params.spots[1].selected = false;
    let toggled = scene.render(&prepare(&params), FRAME);
    let toggle_error = delta_e_max(&toggled, &later_only);
    assert!(
        toggle_error <= 0.1,
        "disabled vs absent ΔE00 max {toggle_error}"
    );
    assert!(
        delta_e_max(&toggled, &full) > 0.1,
        "turning off a patch must change the result"
    );
    println!(
        "tile/full ΔE00 max {tile_error:.6}; disabled/absent ΔE00 max {toggle_error:.6}; reopen exact"
    );
}

#[derive(Default)]
struct CountHeals(Cell<usize>);

impl HealEngine for CountHeals {
    fn heal(
        &self,
        image: &RoiImage,
        alpha: &RoiAlpha,
        offset: [f32; 2],
        params: &PoissonParams,
        cancel: &dyn CancelToken,
    ) -> Result<RoiImage, HealError> {
        self.0.set(self.0.get() + 1);
        CpuHealEngine.heal(image, alpha, offset, params, cancel)
    }

    fn pick_source(
        &self,
        _: &RoiImage,
        _: &SourcePickParams<'_>,
        _: &dyn CancelToken,
    ) -> Result<[f32; 2], HealError> {
        panic!("render uses saved sources");
    }

    fn clone(&self, _: &RoiImage, _: &RoiAlpha, _: [f32; 2]) -> Result<RoiImage, HealError> {
        panic!("blemish uses Poisson heal");
    }

    fn remove_classic(
        &self,
        _: &RoiImage,
        _: &RoiAlpha,
        _: &str,
        _: &ClassicInpaintParams,
        _: &dyn CancelToken,
    ) -> Result<RoiImage, HealError> {
        panic!("blemish uses a saved patch source");
    }
}

// TC-INT-BLM-002 (node)
#[test]
fn amount_opacity_and_toggle_reuse_patches_but_source_and_input_edits_do_not() {
    let scene = Scene::new();
    let node = BlemishNode::default();
    let engine = CountHeals::default();
    let mut params = layer();
    let render = |params: &BlemishLayerParams, opacity, enabled, key| {
        let prepared = node
            .prepare(
                scene.input(key),
                params,
                opacity,
                enabled,
                &engine,
                &Running,
            )
            .unwrap();
        scene.render(&prepared, FRAME)
    };
    let before = scene.pixels(FRAME);
    let full = render(&params, 100, true, 0);
    assert_eq!(engine.0.get(), 2);

    params.amount = 50;
    let quarter = render(&params, 50, true, 0);
    let expected: Vec<_> = before
        .iter()
        .zip(&full)
        .map(|(a, b)| std::array::from_fn(|c| a[c] + 0.25 * (b[c] - a[c])))
        .collect();
    assert!(delta_e_max(&quarter, &expected) < 1e-4);
    params.amount = 0;
    assert_eq!(before, render(&params, 100, true, 0));
    params.amount = 100;
    assert_eq!(before, render(&params, 0, true, 0));
    assert_eq!(before, render(&params, 100, false, 0));

    params.spots[0].selected = false;
    render(&params, 100, true, 0);
    params.spots[0].selected = true;
    assert_eq!(render(&params, 100, true, 0), full);
    assert_eq!(engine.0.get(), 2);

    params.spots[0].src = Some(normalized(73, 37));
    let new_source = render(&params, 100, true, 0);
    assert_ne!(new_source, full);
    assert_eq!(engine.0.get(), 3);
    assert_eq!(render(&params, 100, true, 1), new_source);
    assert_eq!(engine.0.get(), 5);

    let mut masked = Scene::new();
    let protected = pixel_at(48, 37);
    masked.support[protected] = 0.0;
    let prepared = node
        .prepare(masked.input(2), &params, 100, true, &engine, &Running)
        .unwrap();
    assert_eq!(engine.0.get(), 7);
    let masked = masked.render(&prepared, FRAME);
    assert_eq!(
        masked[protected].map(f32::to_bits),
        before[protected].map(f32::to_bits)
    );
    assert!(delta_e_max(&masked, &before) > 0.5);

    params.spots[1].selected = false;
    params.spots[0].src = Some(SpotSource { x: 0.0, y: 0.0 });
    assert_eq!(render(&params, 100, true, 1), before);
    assert_eq!(
        engine.0.get(),
        7,
        "a source outside the input grid must be skipped"
    );
}
