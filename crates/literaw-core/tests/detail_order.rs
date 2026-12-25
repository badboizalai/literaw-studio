//! T-P09-08: executor N04N/N10D gắn vào đồ thị (CHG-005) + tile halo.
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

use std::collections::HashMap;
use std::sync::Arc;

use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D65_XY, REC2020, mat_vec};
use literaw_core::graph::cache::{CacheBudget, CacheEntry, CachePayload, cache_key};
use literaw_core::graph::registry::{DenoiseNode, SharpenNode, default_registry, denoise_key_ext};
use literaw_core::graph::{
    AdapterClass, CpuExecutor, ExecError, ExecRequest, MemoryNodeCache, NodeExec, NodeId,
    NodeInput, PipelineGraph, Purpose, Quality, RenderCtx, Roi,
};
use literaw_core::nodes::demosaic::CfaKind;
use literaw_core::nodes::denoise::{DENOISE_IMPL, NoiseModel};
use literaw_core::params::{DemosaicMethod, DevelopParams, SourceKind};
use tokio_util::sync::CancellationToken;

/// Đủ rộng để tile ở giữa có trọn halo 126 px của N04N mà không chạm mép ảnh.
const W: u32 = 320;
const H: u32 = 192;

fn model() -> NoiseModel {
    NoiseModel {
        a: [1e-3; 3],
        b: [1e-4; 3],
        wb: [2.0, 1.0, 1.5],
        valid_bins: [32; 3],
        fallback: false,
        impl_version: DENOISE_IMPL.to_string(),
    }
}

fn params() -> DevelopParams {
    let mut p = DevelopParams::defaults_for(SourceKind::Raw);
    p.denoise.luma = 60;
    p.denoise.chroma = 60;
    p.sharpen.amount = 80;
    p.sharpen.radius = 1.5;
    p.sharpen.mask = 40;
    p.sharpen.detail = 100;
    p
}

/// Ảnh có cạnh, gradient và nhiễu tất định; `channels` = 4 ⇒ A là bitmask clip của N04.
fn image(w: u32, h: u32, channels: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let step = if (x / 23 + y / 19) % 2 == 0 {
                0.1
            } else {
                0.45
            };
            for c in 0..channels as u32 {
                let n =
                    (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ (c * 83_492_791))
                        .wrapping_mul(2_654_435_761)
                        >> 22;
                let v = step + 0.1 * x as f32 / w as f32 + (n as f32 / 1024.0 - 0.5) * 0.06;
                out.push(if c == 3 { (x % 3) as f32 } else { v });
            }
        }
    }
    out
}

fn full(w: u32, h: u32) -> Roi {
    Roi { x: 0, y: 0, w, h }
}

fn run(
    node: &dyn NodeExec,
    p: &DevelopParams,
    roi: Roi,
    level: u8,
    px: Vec<f32>,
) -> Result<Vec<f32>, ExecError> {
    let entry = Arc::new(CacheEntry::new(
        CachePayload::Cpu(Arc::from(px)),
        0,
        NodeId("N04"),
        level,
        String::new(),
    ));
    let cancel = CancellationToken::new();
    let out = node.run_cpu(
        p,
        NodeInput {
            inputs: &[entry],
            roi,
            level,
            quality: Quality::Export,
            cancel: &cancel,
        },
    )?;
    match out.payload {
        CachePayload::Cpu(d) => Ok(d.to_vec()),
        _ => panic!("f32"),
    }
}

/// Render theo tile 64 px: mỗi tile đọc thêm `halo`, chỉ giữ phần lõi.
fn tiled(
    node: &dyn NodeExec,
    p: &DevelopParams,
    src: &[f32],
    channels: usize,
    halo: u32,
) -> Vec<f32> {
    let mut out = vec![0.0; src.len()];
    for ty in (0..H).step_by(64) {
        for tx in (0..W).step_by(64) {
            let (x0, y0) = (tx.saturating_sub(halo), ty.saturating_sub(halo));
            let (x1, y1) = ((tx + 64 + halo).min(W), (ty + 64 + halo).min(H));
            let roi = Roi {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            };
            let row = |y: u32, x: u32, len: u32| {
                let at = (y * W + x) as usize * channels;
                at..at + len as usize * channels
            };
            let crop: Vec<f32> = (y0..y1)
                .flat_map(|y| src[row(y, x0, roi.w)].iter().copied())
                .collect();
            let res = run(node, p, roi, 0, crop).unwrap();
            let core_w = 64.min(W - tx);
            for y in ty..(ty + 64).min(H) {
                let at = ((y - y0) * roi.w + tx - x0) as usize * channels;
                out[row(y, tx, core_w)].copy_from_slice(&res[at..at + core_w as usize * channels]);
            }
        }
    }
    out
}

fn max_de00(a: &[f32], b: &[f32], channels: usize) -> f64 {
    let m = REC2020.rgb_to_xyz().unwrap();
    let white = D65_XY.to_xyz().unwrap();
    let lab = |p: &[f32]| {
        xyz_to_lab(
            mat_vec(&m, [p[0], p[1], p[2]].map(|v| f64::from(v.max(0.0)))),
            white,
        )
    };
    a.chunks_exact(channels)
        .zip(b.chunks_exact(channels))
        .map(|(a, b)| delta_e_2000(lab(a), lab(b)))
        .fold(0.0, f64::max)
}

// TC-INT-PIPE-009: tile + halo đã đăng ký khớp full-frame (ΔE00 max ≤ 0,1), N04N và N10D.
#[test]
fn tiles_match_full_frame() {
    let p = params();
    let reg = default_registry();
    let denoise = DenoiseNode::new(model(), Some(CfaKind::Bayer));
    let cases: [(&dyn NodeExec, usize); 2] = [(&denoise, 4), (&SharpenNode, 3)];
    for (node, channels) in cases {
        let halo = (reg.get(node.id()).unwrap().halo_px_at_l0)(&p);
        let src = image(W, H, channels);
        let whole = run(node, &p, full(W, H), 0, src.clone()).unwrap();
        assert!(
            max_de00(&whole, &src, channels) > 1.0,
            "{} phải đổi ảnh",
            node.id().0
        );
        let de = max_de00(&tiled(node, &p, &src, channels, halo), &whole, channels);
        assert!(de <= 0.1, "{}: seam ΔE00 {de}", node.id().0);
        // Đối chứng: không halo thì phải lộ seam, nếu không phép đo trên vô nghĩa.
        let bare = max_de00(&tiled(node, &p, &src, channels, 0), &whole, channels);
        assert!(bare > 0.1, "{}: ΔE00 halo 0 = {bare}", node.id().0);
    }
}

// CHG-0060 (REQ-P11-14, REQ-P09-13): chroma 50, tile với H = roundup16(halo của node) trùng
// full-frame từng bit; halo 30 cũ của CHG-005 lộ đường nối.
#[test]
fn chroma_50_tiles_equal_full_frame_with_registry_halo() {
    let mut p = params();
    (p.denoise.luma, p.denoise.chroma) = (0, 50);
    let halo = (default_registry()
        .get(NodeId("N04N"))
        .unwrap()
        .halo_px_at_l0)(&p);
    let src = image(W, H, 4);
    for method in [DemosaicMethod::Rcd, DemosaicMethod::Hq] {
        p.demosaic.method = method;
        let node = DenoiseNode::new(model(), Some(CfaKind::Bayer));
        let whole = run(&node, &p, full(W, H), 0, src.clone()).unwrap();
        assert_ne!(whole, src, "{method:?} phải đổi ảnh");
        let tiles = |halo| tiled(&node, &p, &src, 4, halo);
        assert!(tiles(halo.next_multiple_of(16)) == whole, "{method:?}");
        assert!(tiles(30) != whole, "{method:?}: halo 30 phải lộ đường nối");
    }
}

#[test]
fn denoise_keeps_alpha_and_handles_halfsize_frames() {
    let (p, node) = (params(), DenoiseNode::new(model(), Some(CfaKind::Bayer)));
    let src = image(W / 2, H / 2, 4);
    // N04 half-size: khung nhỏ hơn roi, level 1.
    let out = run(&node, &p, full(W, H), 1, src.clone()).unwrap();
    assert_eq!(out.len(), src.len());
    assert_ne!(out, src);
    assert!(
        out.chunks_exact(4)
            .zip(src.chunks_exact(4))
            .all(|(a, b)| a[3].to_bits() == b[3].to_bits())
    );
    assert!(run(&node, &p, full(W, H), 0, vec![0.0; 7]).is_err());
}

// CHG-0055: N04N chọn `h` sắc độ theo đúng thuật toán mà N04 giải ra, chỉ từ tham số và CFA.
#[test]
fn denoise_gains_follow_the_demosaic_algorithm() {
    let src = image(W, H, 4);
    let out = |cfa, method| {
        let mut p = params();
        p.demosaic.method = method;
        run(
            &DenoiseNode::new(model(), cfa),
            &p,
            full(W, H),
            0,
            src.clone(),
        )
        .unwrap()
    };

    let bayer = Some(CfaKind::Bayer);
    // `run` dùng Quality::Export ⇒ auto = HQ.
    assert_eq!(
        out(bayer, DemosaicMethod::Auto),
        out(bayer, DemosaicMethod::Hq)
    );
    assert_ne!(
        out(bayer, DemosaicMethod::Rcd),
        out(bayer, DemosaicMethod::Hq)
    );
    // X-Trans đổi `rcd` thành M1; nguồn RGB không có demosaic.
    assert_eq!(
        out(Some(CfaKind::XTrans), DemosaicMethod::Rcd),
        out(bayer, DemosaicMethod::Hq)
    );
    assert_eq!(
        out(None, DemosaicMethod::Rcd),
        out(bayer, DemosaicMethod::Hq)
    );
}

#[test]
fn skipped_nodes_pass_input_through() {
    let mut p = params();
    p.denoise.luma = 0;
    p.denoise.chroma = 0;
    let src = image(W, H, 4);
    let node = DenoiseNode::new(model(), Some(CfaKind::Bayer));
    assert_eq!(run(&node, &p, full(W, H), 0, src.clone()).unwrap(), src);
    // σ/2^L < 0,5 ⇒ N10D bỏ qua (REQ-P09-10).
    let src = image(W, H, 3);
    assert_eq!(
        run(&SharpenNode, &p, full(W, H), 2, src.clone()).unwrap(),
        src
    );
}

#[test]
fn noise_model_changes_denoise_cache_key() {
    let desc = default_registry().get(NodeId("N04N")).unwrap();
    // CHG-0063: N04N impl_version nâng từ 2 → 3 để làm mất hiệu lực cache cũ.
    assert!(desc.impl_version >= 3, "N04N impl_version phải ≥ 3");
    let ctx = ctx();
    let key = |m: &NoiseModel| {
        cache_key(
            desc,
            &[0; 32],
            &[],
            &denoise_key_ext(m),
            full(W, H),
            0,
            Quality::Export,
            &ctx,
        )
    };
    let mut other = model();
    other.b[1] *= 2.0;
    assert_eq!(key(&model()), key(&model()));
    assert_ne!(key(&model()), key(&other));
    let mut old_ver = model();
    old_ver.impl_version = "dn-v1.2".to_string();
    assert_ne!(
        key(&model()),
        key(&old_ver),
        "đổi NoiseModel::impl_version phải đổi cache key N04N"
    );
}

fn ctx() -> RenderCtx {
    RenderCtx {
        source_fast_hash: "b3:aa".into(),
        decoder_version: "libraw-0.21@x".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    }
}

/// Đứng thay các node khác: N04 phát ảnh RGBA, N05 bỏ A, còn lại chuyển tiếp.
struct Pass(NodeId);

impl NodeExec for Pass {
    fn id(&self) -> NodeId {
        self.0
    }

    fn run_cpu(&self, _p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let data: Vec<f32> = match input.inputs.first().map(|e| &e.payload) {
            Some(CachePayload::Cpu(d)) if self.0.0 == "N05" => {
                d.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect()
            }
            Some(CachePayload::Cpu(d)) if self.0.0 != "N04" => d.to_vec(),
            _ => image(input.roi.w, input.roi.h, 4),
        };
        Ok(CacheEntry::new(
            CachePayload::Cpu(data.into()),
            0,
            self.0,
            input.level,
            String::new(),
        ))
    }
}

// CHG-005: thứ tự N04 → N04N → N04R → N05 … N10 → N10D → N11, chạy được bằng CpuExecutor.
#[test]
fn graph_runs_detail_executors_in_order() {
    let registry = default_registry();
    let graph = PipelineGraph::build(registry, SourceKind::Raw, Purpose::Preview).unwrap();
    let order = ["N04", "N04N", "N04R", "N05", "N10", "N10D", "N11"]
        .map(|id| graph.index_of(NodeId(id)).unwrap());
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");

    let mut nodes: HashMap<NodeId, Box<dyn NodeExec>> = graph
        .topo()
        .iter()
        .map(|&id| (id, Box::new(Pass(id)) as Box<dyn NodeExec>))
        .collect();
    nodes.insert(
        NodeId("N04N"),
        Box::new(DenoiseNode::new(model(), Some(CfaKind::Bayer))),
    );
    nodes.insert(NodeId("N10D"), Box::new(SharpenNode));
    let cache = MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 1 << 30,
    });
    let out = CpuExecutor::new(registry, &graph, &nodes, &cache)
        .run(&ExecRequest {
            params: &params(),
            ctx: &ctx(),
            session: "s",
            roi: full(W, H),
            level: 0,
            quality: Quality::Export,
            cancel: &CancellationToken::new(),
        })
        .unwrap();
    assert!(matches!(&out.payload, CachePayload::Cpu(d) if d.len() == (W * H * 3) as usize));
}
