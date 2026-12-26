//! SPEC-P05 T-P05-06 — N07: gain = 2^(ev + base_ev), fused vs unfused, passthrough khi trung tính.
#![allow(clippy::unwrap_used)]
use std::collections::HashMap;
use std::sync::Arc;

use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_core::graph::cache::{
    AdapterClass, CacheBudget, CacheEntry, CachePayload, MemoryNodeCache, NodeCache, Quality,
    RenderCtx, Roi,
};
use literaw_core::graph::exec_cpu::{CpuExecutor, ExecError, ExecRequest, NodeExec, NodeInput};
use literaw_core::graph::graph::{PipelineGraph, Purpose};
use literaw_core::graph::registry::{NodeDesc, NodeId, NodeRegistry, default_registry};
use literaw_core::nodes::color_base::{ColorBaseNode, ColorBaseSource, color_base_px};
use literaw_core::nodes::exposure::{BaseEv, ExposureNode};
use literaw_core::params::SourceKind;
use literaw_core::params::{DevelopParams, Exposure};
use tokio_util::sync::CancellationToken;

fn params(ev: f32) -> DevelopParams {
    DevelopParams {
        exposure: Exposure {
            ev,
            ..Exposure::default()
        },
        ..DevelopParams::default()
    }
}

fn source(base_ev: BaseEv) -> ColorBaseSource {
    let cm = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    ColorBaseSource {
        model: CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm))
            .unwrap(),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
        base_ev,
    }
}

fn run(node: &dyn NodeExec, p: &DevelopParams, input: &[f32]) -> Vec<f32> {
    let entry = CacheEntry::new(
        CachePayload::Cpu(Arc::from(input)),
        0,
        NodeId("N06"),
        0,
        String::new(),
    );
    let token = CancellationToken::new();
    let out = node
        .run_cpu(
            p,
            NodeInput {
                inputs: &[Arc::new(entry)],
                roi: Roi {
                    x: 0,
                    y: 0,
                    w: 1,
                    h: 1,
                },
                level: 0,
                quality: Quality::Export,
                cancel: &token,
            },
        )
        .unwrap();
    match &out.payload {
        CachePayload::Cpu(d) => d.to_vec(),
        _ => unreachable!("f32"),
    }
}

/// Làm tròn về mantissa 10 bit của binary16 (đủ cho trị trong dải chuẩn của f16).
fn f16_round(v: f32) -> f32 {
    f32::from_bits((v.to_bits() + 0x0FFF) & !0x1FFF)
}

// TC-UNIT-COLOR-013: +1 / −1 / +5 EV ⇒ ×2 / ×0,5 / ×32, sai số < 0,5% sau RGBA16F
#[test]
fn exposure_scales_linearly_after_f16_storage() {
    let input: Vec<f32> = (1..=600u16).map(|i| f32::from(i) * 0.00321).collect();
    for (ev, k) in [(1.0, 2.0), (-1.0, 0.5), (5.0, 32.0)] {
        let out = run(&ExposureNode(BaseEv::default()), &params(ev), &input);
        for (&i, &o) in input.iter().zip(&out) {
            let rel = (f16_round(o) / (f16_round(i) * k) - 1.0).abs();
            assert!(rel < 5e-3, "ev {ev}: {i} -> {o} ({rel})");
        }
    }
}

// TC-UNIT-COLOR-013: base_ev cộng đủ 4 nguồn
#[test]
fn base_ev_adds_four_sources() {
    let base = BaseEv {
        dng_baseline: 0.5,
        dcp_offset: 0.25,
        profile_offset: 0.125,
        camera_table: 0.125,
    };
    let out = run(&ExposureNode(base), &params(0.0), &[0.25, 0.5, 1.0]);
    assert_eq!(out, [0.5, 1.0, 2.0]);
    let from = BaseEv::from_sources(0.5, None, None);
    assert_eq!(from.total().to_bits(), 0.5f32.to_bits());
}

// Trị hỏng từ metadata không được tạo NaN/Inf (REQ-P04-19)
#[test]
fn hostile_base_ev_stays_finite() {
    for v in [1e9, -1e9, f32::NAN, f32::INFINITY] {
        let base = BaseEv {
            dng_baseline: v,
            ..BaseEv::default()
        };
        let out = run(&ExposureNode(base), &params(5.0), &[0.0, 0.5, 65504.0]);
        assert!(out.iter().all(|c| c.is_finite()), "{v}: {out:?}");
    }
}

// Fused (color_base) vs unfused (N06 → N07) cùng bit ⇒ ΔE00 = 0 < 0,05; bit4 chỉ bật khi gộp N07
#[test]
fn fused_equals_unfused() {
    let base = BaseEv {
        dng_baseline: 0.3,
        ..BaseEv::default()
    };
    let p = params(1.2);
    let src = Arc::new(source(base));
    let fused = src.resolve(&p).unwrap();
    assert_ne!(fused.flags & (1 << 4), 0);
    let cam = [0.2f32, 0.4, 0.1, 0.9, 0.05, 0.01, 0.5, 0.5, 0.5];
    let balanced: Vec<f32> = cam
        .iter()
        .enumerate()
        .map(|(i, v)| v * fused.wb_mul[i % 3])
        .collect();
    let n06 = run(&ColorBaseNode(Arc::clone(&src)), &p, &balanced);
    let n07 = run(&ExposureNode(base), &p, &n06);
    let want: Vec<u32> = cam
        .chunks_exact(3)
        .flat_map(|c| color_base_px([c[0], c[1], c[2]], &fused))
        .map(f32::to_bits)
        .collect();
    assert_eq!(n07.into_iter().map(f32::to_bits).collect::<Vec<_>>(), want);

    let neutral = source(BaseEv::default()).resolve(&params(0.0)).unwrap();
    assert_eq!(neutral.exposure_gain.to_bits(), 1.0f32.to_bits());
    assert_eq!(neutral.flags & (1 << 4), 0);
}

struct Root;

impl NodeExec for Root {
    fn id(&self) -> NodeId {
        NodeId("N00")
    }

    fn run_cpu(&self, _: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        Ok(CacheEntry::new(
            CachePayload::Cpu(Arc::from([0.25f32; 3])),
            12,
            self.id(),
            input.level,
            String::new(),
        ))
    }
}

// REQ-P05-21: ev = 0 + as_shot ⇒ N07 bị bỏ qua, key/entry đầu ra là của node đầu vào
#[test]
fn neutral_exposure_passes_input_key_through() {
    let n07 = *default_registry().get(NodeId("N07")).unwrap();
    let registry = NodeRegistry {
        nodes: Box::leak(Box::new([
            NodeDesc {
                id: NodeId("N00"),
                inputs: &[],
                sections: &[],
                ..n07
            },
            NodeDesc {
                inputs: &[NodeId("N00")],
                ..n07
            },
        ])),
    };
    let graph = PipelineGraph::build(&registry, SourceKind::Raw, Purpose::Preview).unwrap();
    let cache = MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 1 << 20,
        cpu_bytes: 1 << 20,
    });
    let nodes: HashMap<NodeId, Box<dyn NodeExec>> = [
        Box::new(Root) as Box<dyn NodeExec>,
        Box::new(ExposureNode(BaseEv::default())),
    ]
    .into_iter()
    .map(|n| (n.id(), n))
    .collect();
    let exec = CpuExecutor::new(&registry, &graph, &nodes, &cache);
    let ctx = RenderCtx {
        source_fast_hash: "b3:aa".into(),
        decoder_version: "test".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    };
    let token = CancellationToken::new();
    let render = |ev| {
        exec.run(&ExecRequest {
            params: &params(ev),
            roi: Roi {
                x: 0,
                y: 0,
                w: 1,
                h: 1,
            },
            level: 0,
            quality: Quality::Export,
            ctx: &ctx,
            session: "s",
            cancel: &token,
        })
        .unwrap()
    };
    assert_eq!(render(0.0).node, NodeId("N00"));
    assert_eq!(cache.stats().misses, 1);
    assert_eq!(render(1.0).node, NodeId("N07"));
    assert_eq!(cache.stats().misses, 2);
}
