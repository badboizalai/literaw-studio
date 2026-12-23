//! SPEC-U04 T-U04-06: Before params, when the Before frame is rendered again, O → V matrix.
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

use std::collections::HashMap;

use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D65_XY, REC2020, mat_vec};
use literaw_core::compare::{
    BeforeJob, CompareBase, CompareInput, CompareMode, CompareState, SourceFrame, geom_view_map,
    params_before,
};
use literaw_core::geom::frames::{Homography, map_point, perspective_homography};
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::graph::registry::{SharpenNode, default_registry};
use literaw_core::graph::{
    AdapterClass, CacheBudget, CacheEntry, CachePayload, CpuExecutor, ExecError, ExecRequest,
    MemoryNodeCache, NodeExec, NodeId, NodeInput, PipelineGraph, Purpose, Quality, RenderCtx, Roi,
};
use literaw_core::nodes::curve::node::CurveNode;
use literaw_core::nodes::hsl::node::HslNode;
use literaw_core::params::{DevelopParams, SourceKind};
use serde_json::json;
use tokio_util::sync::CancellationToken;

const W: u32 = 48;
const H: u32 = 32;
const VIEW: (Roi, u8) = (
    Roi {
        x: 0,
        y: 0,
        w: W,
        h: H,
    },
    0,
);

/// Crop 4:5, 3° rotation, tone/curve/HSL edits, one retouch layer and one heal op.
fn edited() -> DevelopParams {
    let mut p = DevelopParams::defaults_for(SourceKind::Raw);
    let c = &mut p.geometry.crop;
    (c.x, c.y, c.w, c.h, c.angle) = (0.2, 0.1, 0.5, 0.8, 3.0);
    p.tone.shadows = 40;
    p.curve.rgb = vec![[0.0, 0.05], [0.5, 0.65], [1.0, 1.0]];
    p.hsl.orange.s = -60;
    p.vibrance = 50;
    p.retouch.layers = vec![json!({"type": "skin_smooth", "amount": 40})];
    p.heal.ops = vec![json!({"type": "heal"})];
    p
}

fn input(params: &DevelopParams, rev: u32) -> CompareInput<'_> {
    CompareInput {
        session_id: "s",
        params,
        kind: SourceKind::Raw,
        rev,
        view: VIEW,
    }
}

/// Takes the waiting Before render and finishes it.
fn render(state: &mut CompareState) -> Option<BeforeJob> {
    let before = state.next_job(true)?;
    assert!(state.finish(before.job.generation, true));
    Some(before)
}

// TC-INT-VIEW-001 (AC-U04-09): both bases keep the geometry and reset only what they should.
#[test]
fn params_before_resets_the_right_sections() {
    let now = edited();
    for kind in [SourceKind::Raw, SourceKind::Rgb] {
        let original = params_before(&now, kind, CompareBase::Original);
        assert_eq!(original.geometry, now.geometry);
        let mut rest = original;
        rest.geometry = DevelopParams::default().geometry;
        assert_eq!(rest, DevelopParams::defaults_for(kind));
    }

    let pre = params_before(&now, SourceKind::Raw, CompareBase::PreRetouch);
    assert!(pre.retouch.layers.is_empty() && pre.heal.ops.is_empty());
    let mut back = pre.clone();
    (back.retouch, back.heal) = (now.retouch.clone(), now.heal.clone());
    assert_eq!(back, now);
    // Nothing to reset: Before is the current develop.
    assert_eq!(
        params_before(&pre, SourceKind::Raw, CompareBase::PreRetouch),
        pre
    );
}

// TC-INT-VIEW-001 (REQ-U04-13): which edits make the Before frame stale, per base.
#[test]
fn before_frame_survives_the_edits_it_does_not_show() {
    type Edit = fn(&mut DevelopParams);
    let tone: Edit = |p| p.tone.shadows += 1;
    let retouch: Edit = |p| p.retouch.layers.clear();
    let heal: Edit = |p| p.heal.ops.clear();
    let crop: Edit = |p| p.geometry.crop.x += 0.05;
    for (base, edit, stale) in [
        (CompareBase::Original, tone, false),
        (CompareBase::Original, retouch, false),
        (CompareBase::Original, crop, true),
        (CompareBase::PreRetouch, tone, true),
        (CompareBase::PreRetouch, retouch, false),
        (CompareBase::PreRetouch, heal, false),
        (CompareBase::PreRetouch, crop, true),
    ] {
        let mut p = edited();
        let mut state = CompareState::default();
        state.set(CompareMode::Prepare, base, &input(&p, 1));
        let first = render(&mut state).unwrap();
        assert_eq!(first.params, params_before(&p, SourceKind::Raw, base));
        assert_eq!((first.job.req.rev, first.job.req.roi), (1, VIEW.0));

        edit(&mut p);
        state.update(&input(&p, 2));
        state.set(CompareMode::Show, base, &input(&p, 2));
        assert_eq!(render(&mut state).is_some(), stale, "{base:?}");
    }

    // Another base, level or region is another frame; `Off` drops it.
    let p = edited();
    let mut state = CompareState::default();
    state.set(CompareMode::Show, CompareBase::Original, &input(&p, 1));
    render(&mut state).unwrap();
    state.set(CompareMode::Show, CompareBase::PreRetouch, &input(&p, 1));
    render(&mut state).unwrap();
    let mut zoomed = input(&p, 1);
    zoomed.view.1 = 2;
    state.update(&zoomed);
    assert_eq!(render(&mut state).unwrap().job.req.level, 2);
    state.set(CompareMode::Off, CompareBase::Original, &zoomed);
    assert!(render(&mut state).is_none());
    state.set(CompareMode::Show, CompareBase::PreRetouch, &zoomed);
    assert!(render(&mut state).is_some());
}

// REQ-U04-13: `prepare` waits for idle and gives way to edits; `show` does neither.
#[test]
fn prepare_has_low_priority() {
    let mut p = edited();
    let mut state = CompareState::default();
    let base = CompareBase::Original;
    state.set(CompareMode::Prepare, base, &input(&p, 1));
    assert!(state.next_job(false).is_none());
    let running = state.next_job(true).unwrap();
    p.tone.shadows += 1;
    state.update(&input(&p, 2));
    assert!(running.job.cancel.is_cancelled());
    assert!(!state.finish(running.job.generation, true));

    // Holding `\` while the frame is being prepared speeds it up without starting over.
    let running = state.next_job(true).unwrap();
    state.set(CompareMode::Show, base, &input(&p, 2));
    p.tone.shadows += 1;
    state.update(&input(&p, 3));
    assert!(!running.job.cancel.is_cancelled());
    assert!(state.finish(running.job.generation, true));

    p.geometry.crop.x += 0.05;
    state.update(&input(&p, 4));
    let failed = state.next_job(false).unwrap();
    assert!(!state.finish(failed.job.generation, false));
    state.update(&input(&p, 5));
    assert!(state.next_job(false).is_some(), "retried after a failure");
}

/// xorshift64* (NFR-034).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

// TC-INT-VIEW-003 (AC-U04-12): the matrix agrees with P10's point mapping within 0.5 px.
#[test]
fn view_map_matches_the_geometry_map() {
    const SRC: (u32, u32) = (6000, 4000);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for i in 0..64u16 {
        let mut geometry = edited().geometry;
        geometry.rotate = i % 4 * 90;
        geometry.flip_h = i / 4 % 2 == 1;
        geometry.crop.angle = [0.0, 3.0, -20.0][usize::from(i % 3)];
        if i % 5 != 0 {
            let p = &mut geometry.perspective;
            (p.v, p.h, p.rotate, p.scale) = (30, -20, 2.5, 110);
        }
        let source = SourceFrame {
            size: SRC,
            exif: (i / 8) as u8 + 1,
            focal_35mm: (i % 2 == 0).then_some(50.0),
        };

        // Reference: P10's own chain, with Ω = user rotate, then flip, on top of EXIF.
        let mut orient =
            Orientation::rotate_cw((i % 4) as u8).compose(Orientation::from_exif(source.exif));
        if geometry.flip_h {
            orient = Orientation::flip_h().compose(orient);
        }
        let o_size = if orient.swaps_axes() {
            (SRC.1, SRC.0)
        } else {
            SRC
        };
        let Homography { h, h_inv } =
            perspective_homography(&geometry.perspective, o_size, source.focal_35mm, true);
        let c = &geometry.crop;
        let crop = CropRect {
            x: c.x.into(),
            y: c.y.into(),
            w: c.w.into(),
            h: c.h.into(),
            angle_deg: c.angle.into(),
        };
        let px = |n: u32, f: f64| (f64::from(n) * f).round();
        let out = [px(o_size.0, crop.w), px(o_size.1, crop.h)];
        #[allow(clippy::cast_sign_loss)]
        let map = GeomMap {
            src_size: SRC,
            out_size: (out[0] as u32, out[1] as u32),
            out_scale: 1.0,
            lens: None,
            orient,
            h,
            h_inv,
            crop,
        };

        let (m, got_crop) = geom_view_map(&geometry, &source);
        assert_eq!((got_crop.x, got_crop.h), (c.x, c.h));
        let m: [[f64; 3]; 3] =
            std::array::from_fn(|r| std::array::from_fn(|k| f64::from(m[r * 3 + k])));
        for _ in 0..200 {
            let o = [rng.next(), rng.next()];
            let s = map.oriented_to_source(o).unwrap();
            let Some(want) = map.source_to_view(s) else {
                continue;
            };
            let got = map_point(&m, o).unwrap();
            let err = (got[0] * out[0] - want[0]).hypot(got[1] * out[1] - want[1]);
            assert!(err <= 0.5, "config {i}, {o:?}: off by {err} px");
        }
    }
}

/// Stands in for the nodes that have no CPU executor: N04 emits the image, N05 drops alpha, N15
/// darkens when there is a retouch layer, the others copy their input.
struct Stub(NodeId);

impl NodeExec for Stub {
    fn id(&self) -> NodeId {
        self.0
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let data: Vec<f32> = match input.inputs.first().map(|e| &e.payload) {
            Some(CachePayload::Cpu(d)) if self.0.0 == "N05" => {
                d.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect()
            }
            Some(CachePayload::Cpu(d)) if self.0.0 == "N15" && !p.retouch.layers.is_empty() => {
                d.iter().map(|v| v * 0.5).collect()
            }
            Some(CachePayload::Cpu(d)) if self.0.0 != "N04" => d.to_vec(),
            _ => (0..W * H)
                .flat_map(|i| {
                    let (x, y) = ((i % W) as f32 / W as f32, (i / W) as f32 / H as f32);
                    [0.05 + 0.7 * x, 0.05 + 0.4 * y, 0.1 + 0.2 * x * y, 0.0]
                })
                .collect(),
        };
        let bytes = size_of_val(data.as_slice()) as u64;
        Ok(CacheEntry::new(
            CachePayload::Cpu(data.into()),
            bytes,
            self.0,
            input.level,
            String::new(),
        ))
    }
}

fn render_chain(params: &DevelopParams, cache: &MemoryNodeCache) -> Vec<f32> {
    let registry = default_registry();
    let graph = PipelineGraph::build(registry, SourceKind::Raw, Purpose::Preview).unwrap();
    let mut nodes: HashMap<NodeId, Box<dyn NodeExec>> = graph
        .topo()
        .iter()
        .map(|&id| (id, Box::new(Stub(id)) as Box<dyn NodeExec>))
        .collect();
    nodes.insert(NodeId("N09"), Box::new(CurveNode));
    nodes.insert(NodeId("N10D"), Box::new(SharpenNode));
    nodes.insert(NodeId("N11"), Box::new(HslNode::new().unwrap()));
    let out = CpuExecutor::new(registry, &graph, &nodes, cache)
        .run(&ExecRequest {
            params,
            ctx: &RenderCtx {
                source_fast_hash: "b3:aa".into(),
                decoder_version: "libraw-0.21@x".into(),
                working_space: "rec2020_linear",
                display_profile: None,
                adapter: AdapterClass::Cpu,
            },
            session: "s",
            roi: VIEW.0,
            level: VIEW.1,
            quality: Quality::Settled,
            cancel: &CancellationToken::new(),
        })
        .unwrap();
    match &out.payload {
        CachePayload::Cpu(d) => d.to_vec(),
        _ => panic!("CPU payload"),
    }
}

fn p95_de00(a: &[f32], b: &[f32]) -> f64 {
    let m = REC2020.rgb_to_xyz().unwrap();
    let white = D65_XY.to_xyz().unwrap();
    let lab = |p: &[f32]| {
        xyz_to_lab(
            mat_vec(&m, [p[0], p[1], p[2]].map(|v| f64::from(v.max(0.0)))),
            white,
        )
    };
    assert_eq!(a.len(), b.len());
    let mut de: Vec<f64> = a
        .chunks_exact(3)
        .zip(b.chunks_exact(3))
        .map(|(a, b)| delta_e_2000(lab(a), lab(b)))
        .collect();
    de.sort_by(f64::total_cmp);
    de[de.len() * 95 / 100]
}

// TC-GOLD-VIEW-001 (AC-U04-09), the part the CPU chain covers: the Before frame, rendered with the
// node cache already warm from the edited image, equals a cold render of the reference params.
// N09, N10D and N11 are the real nodes. N17 is a stub, so this says nothing about crop alignment.
#[test]
fn before_frame_matches_a_cold_reference_render() {
    let now = edited();
    let mut original = DevelopParams::defaults_for(SourceKind::Raw);
    original.geometry = now.geometry.clone();
    let mut pre_retouch = now.clone();
    pre_retouch.retouch.layers.clear();
    pre_retouch.heal.ops.clear();

    let budget = || {
        MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 64 << 20,
        })
    };
    let warm = budget();
    let after = render_chain(&now, &warm);
    for (base, reference) in [
        (CompareBase::Original, original),
        (CompareBase::PreRetouch, pre_retouch),
    ] {
        let before = render_chain(&params_before(&now, SourceKind::Raw, base), &warm);
        let want = render_chain(&reference, &budget());
        let de = p95_de00(&before, &want);
        assert!(de <= 0.5, "{base:?}: ΔE00 p95 {de}");
        assert!(p95_de00(&before, &after) > 1.0, "{base:?} equals After");
    }
}
