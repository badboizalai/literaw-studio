//! Static `NodeRegistry` for N00–N20 (excluding unused N03), N04N, N04R, N10D, and A01–A05
//! (REQ-P02-09, REQ-P02-22, REQ-P02-23).

use std::sync::Arc;

use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::DRT_V1;

use crate::graph::cache::{CacheEntry, CachePayload, Roi};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::nodes::demosaic::{CfaKind, resolve_algo};
use crate::nodes::denoise::{DenoiseConsts, DenoiseResolved, NoiseModel, run_denoise};
use crate::nodes::sharpen::SharpenResolved;
use crate::params::{DevelopParams, HlReconstruct};

/// Validated node identifier matching `^(N\d{2}[DNR]?|A\d{2})$` (REQ-P02-23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub &'static str);

impl NodeId {
    /// Returns `true` if the identifier matches `^(N\d{2}[DNR]?|A\d{2})$`.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let bytes = self.0.as_bytes();
        match bytes {
            [b'N', d1, d2] if d1.is_ascii_digit() && d2.is_ascii_digit() => true,
            [b'N', d1, d2, suffix]
                if d1.is_ascii_digit()
                    && d2.is_ascii_digit()
                    && matches!(suffix, b'D' | b'N' | b'R') =>
            {
                true
            }
            [b'A', d1, d2] if d1.is_ascii_digit() && d2.is_ascii_digit() => true,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheClass {
    None,
    Normal,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Cpu,
    Gpu,
    Ai,
    Mixed,
}

#[derive(Debug, Clone, Copy)]
pub struct NodeDesc {
    pub id: NodeId,
    pub name: &'static str,
    pub kind: NodeKind,
    pub inputs: &'static [NodeId],
    pub sections: &'static [&'static str],
    pub impl_version: u32,
    pub cache: CacheClass,
    pub halo_px_at_l0: fn(&DevelopParams) -> u32,
    pub raw_only: bool,
    pub export_only: bool,
}

impl NodeDesc {
    /// This node can prepare whole-image data at L3 (REQ-P11-15, CHG-0097).
    #[must_use]
    pub fn is_global(&self) -> bool {
        matches!(self.id.0, "N08" | "N10" | "N16")
    }
}

/// Static registry of processing nodes (REQ-P02-09).
#[derive(Debug, Clone, Copy)]
pub struct NodeRegistry {
    pub nodes: &'static [NodeDesc],
}

impl NodeRegistry {
    #[must_use]
    pub fn get(&self, id: NodeId) -> Option<&'static NodeDesc> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

fn halo_zero(_: &DevelopParams) -> u32 {
    0
}

fn halo_const<const PX: u32>(_: &DevelopParams) -> u32 {
    PX
}

fn halo_demosaic(p: &DevelopParams) -> u32 {
    let base = 16;
    let hl = match p.exposure.hl_reconstruct {
        HlReconstruct::Opposed => 8,
        HlReconstruct::Off | HlReconstruct::Clip => 0,
    };
    base + hl
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn halo_sharpen(p: &DevelopParams) -> u32 {
    let gauss = (p.sharpen.radius.clamp(0.0, 100.0) * 3.0).ceil() as u32;
    // REQ-P09-13: the masking path (sigma = 1 Gauss + Sobel) needs 4 px.
    if p.sharpen.mask > 0 {
        gauss.max(4)
    } else {
        gauss
    }
}

static DEFAULT_NODES: [NodeDesc; 28] = [
    NodeDesc {
        id: NodeId("N00"),
        name: "Decode",
        kind: NodeKind::Cpu,
        inputs: &[],
        sections: &[],
        impl_version: 1,
        cache: CacheClass::High,
        halo_px_at_l0: halo_zero,
        raw_only: true,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N01"),
        name: "BlackWhiteCfaNorm",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N00")],
        sections: &[],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: true,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N02"),
        name: "LensVignetting",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N01")],
        sections: &["lens", "-lens.distortion", "-lens.ca"],
        impl_version: 2,
        cache: CacheClass::None,
        halo_px_at_l0: halo_const::<2>,
        raw_only: true,
        export_only: false,
    },
    // N03 intentionally omitted (DEC-054, CHG-005).
    NodeDesc {
        id: NodeId("N04"),
        name: "DemosaicHighlight",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N02")],
        sections: &["demosaic", "exposure.hl_reconstruct"],
        impl_version: 2,
        cache: CacheClass::High,
        halo_px_at_l0: halo_demosaic,
        raw_only: true,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N04N"),
        name: "Denoise",
        kind: NodeKind::Mixed,
        inputs: &[NodeId("N04")],
        sections: &["denoise"],
        impl_version: 3,
        cache: CacheClass::High,
        halo_px_at_l0: halo_const::<{ DenoiseConsts::HALO_PX }>,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N04R"),
        name: "HealCloneRemove",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N04N")],
        sections: &["heal"],
        impl_version: 1,
        cache: CacheClass::High,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N05"),
        name: "WhiteBalance",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N04R")],
        sections: &["wb"],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N06"),
        name: "CameraToWorking",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N05")],
        sections: &["profile"],
        impl_version: 1,
        cache: CacheClass::High,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N07"),
        name: "Exposure",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N06")],
        sections: &["exposure", "-exposure.hl_reconstruct"],
        impl_version: 2,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N08"),
        name: "Tone",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N07")],
        sections: &["tone"],
        impl_version: 1,
        cache: CacheClass::High,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N09"),
        name: "ToneCurve",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N08")],
        sections: &["curve"],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N10"),
        name: "Presence",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N09")],
        sections: &["presence"],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N10D"),
        name: "DetailSharpen",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N10")],
        sections: &["sharpen"],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_sharpen,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N11"),
        name: "HslVibranceSaturation",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N10D")],
        sections: &["hsl", "vibrance", "saturation"],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N12"),
        name: "ColorGrading",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N11")],
        sections: &["grading"],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N13"),
        name: "LookLut",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N12")],
        sections: &["look"],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    // Auxiliary AI/mask analysis nodes (REQ-P02-23, REQ-P02-24).
    NodeDesc {
        id: NodeId("A01"),
        name: "AnalysisImage",
        kind: NodeKind::Mixed,
        inputs: &[],
        sections: &["geometry.orientation", "lens.profile"],
        impl_version: 1,
        cache: CacheClass::Normal,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("A02"),
        name: "FaceAnalysis",
        kind: NodeKind::Ai,
        inputs: &[NodeId("A01")],
        sections: &["ai.face"],
        impl_version: 1,
        cache: CacheClass::High,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("A03"),
        name: "PersonParsing",
        kind: NodeKind::Ai,
        inputs: &[NodeId("A01"), NodeId("A02")],
        sections: &["ai.parsing"],
        impl_version: 1,
        cache: CacheClass::High,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("A05"),
        name: "SceneSegmentation",
        kind: NodeKind::Ai,
        inputs: &[NodeId("A01"), NodeId("A02")],
        sections: &[],
        impl_version: 1,
        cache: CacheClass::High,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("A04"),
        name: "MaskRefine",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("A03"), NodeId("A05")],
        sections: &[],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N14"),
        name: "LocalAdjustments",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N13"), NodeId("A04")],
        sections: &["masks"],
        impl_version: 1,
        cache: CacheClass::High,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N15"),
        name: "RetouchLayers",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N14"), NodeId("A04")],
        sections: &["retouch"],
        impl_version: 1,
        cache: CacheClass::High,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N16"),
        name: "Effects",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N15")],
        sections: &["effects"],
        impl_version: 2,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N17"),
        name: "Geometry",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N16")],
        sections: &["geometry", "lens.distortion", "lens.ca"],
        impl_version: 2,
        cache: CacheClass::None,
        halo_px_at_l0: halo_const::<3>,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N18"),
        name: "OutputTransform",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N17")],
        sections: &[],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: false,
    },
    NodeDesc {
        id: NodeId("N19"),
        name: "ExportSharpenResize",
        kind: NodeKind::Gpu,
        inputs: &[NodeId("N18")],
        sections: &[],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_const::<3>,
        raw_only: false,
        export_only: true,
    },
    NodeDesc {
        id: NodeId("N20"),
        name: "Encode",
        kind: NodeKind::Cpu,
        inputs: &[NodeId("N19")],
        sections: &[],
        impl_version: 1,
        cache: CacheClass::None,
        halo_px_at_l0: halo_zero,
        raw_only: false,
        export_only: true,
    },
];

/// Default static node registry (N00–N20 without N03, plus N04N, N04R, N10D, A01–A05).
pub static NODE_REGISTRY: NodeRegistry = NodeRegistry {
    nodes: &DEFAULT_NODES,
};

#[must_use]
pub fn default_registry() -> &'static NodeRegistry {
    &NODE_REGISTRY
}

// ───────────────────── N04R Heal per-op dirty & keys (CHG-006) ─────────────────────

/// Algorithm version for N04R per-op patch keys, aligned with SPEC-M06 `heal_types::HEAL_IMPL_VERSION`.
pub const HEAL_IMPL_VERSION: u32 = 1;

/// Per-op inputs for N04R chained cache key computation (REQ-P02-40, SPEC-M06 REQ-M06-12).
#[derive(Debug, Clone, Copy)]
pub struct HealOpKeyInput<'a> {
    pub roi: Roi,
    pub params_canonical: &'a [u8],
    pub model_ref: Option<&'a str>,
}

/// Returns `true` iff two non-empty ROIs have a non-empty intersection (overflow-safe).
#[must_use]
pub fn roi_intersects(a: Roi, b: Roi) -> bool {
    if a.w == 0 || a.h == 0 || b.w == 0 || b.h == 0 {
        return false;
    }
    let a_right = u64::from(a.x) + u64::from(a.w);
    let a_bottom = u64::from(a.y) + u64::from(a.h);
    let b_right = u64::from(b.x) + u64::from(b.w);
    let b_bottom = u64::from(b.y) + u64::from(b.h);
    u64::from(a.x) < b_right
        && u64::from(b.x) < a_right
        && u64::from(a.y) < b_bottom
        && u64::from(b.y) < a_bottom
}

/// Computes the sorted indices of heal ops invalidated when `changed_indices` change
/// (REQ-P02-40, AC-P02-23, CHG-006).
///
/// Ops execute sequentially in index order: changing op `k` invalidates `k` and any
/// subsequent op `i > k` whose ROI overlaps (directly or transitively) with a dirty
/// preceding op. Earlier ops (`j < k`) and disjoint later ops remain clean.
#[must_use]
pub fn heal_dirty_ops(rois: &[Roi], changed_indices: &[usize]) -> Vec<usize> {
    let mut dirty = vec![false; rois.len()];
    for &k in changed_indices {
        if let Some(slot) = dirty.get_mut(k) {
            *slot = true;
        }
    }

    let mut out = Vec::new();
    for i in 0..rois.len() {
        if !dirty[i]
            && out
                .iter()
                .any(|&j: &usize| roi_intersects(rois[j], rois[i]))
        {
            dirty[i] = true;
        }
        if dirty[i] {
            out.push(i);
        }
    }
    out
}

/// Per-op N04R patch cache key matching SPEC-M06 `heal_types::patch_key` (REQ-P02-40, REQ-M06-12).
///
/// `prior` holds the keys of earlier ops (`j < k`) whose ROI intersects op `k`, in ascending order.
#[must_use]
pub fn heal_patch_key(
    upstream: &[u8; 32],
    params_canonical: &[u8],
    prior: &[[u8; 32]],
    model_ref: Option<&str>,
) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(&HEAL_IMPL_VERSION.to_le_bytes());
    h.update(upstream);
    h.update(params_canonical);
    for k in prior {
        h.update(k);
    }
    if let Some(m) = model_ref {
        h.update(m.as_bytes());
    }
    *h.finalize().as_bytes()
}

/// Computes chained per-op cache keys for an ordered slice of N04R heal ops (REQ-P02-40).
#[must_use]
pub fn heal_op_keys(upstream: &[u8; 32], ops: &[HealOpKeyInput<'_>]) -> Vec<[u8; 32]> {
    let mut keys: Vec<[u8; 32]> = Vec::with_capacity(ops.len());
    let mut prior: Vec<[u8; 32]> = Vec::new();

    for (i, op) in ops.iter().enumerate() {
        prior.clear();
        for (j, prev) in ops[..i].iter().enumerate() {
            if roi_intersects(prev.roi, op.roi) {
                prior.push(keys[j]);
            }
        }
        keys.push(heal_patch_key(
            upstream,
            op.params_canonical,
            &prior,
            op.model_ref,
        ));
    }
    keys
}

// ───────────────────── N04N / N10D CPU executors (SPEC-P09) ─────────────────────

/// Extra cache-key bytes of N04N: the noise model (SPEC-P09 plan §2.10). Params, level and input
/// are already covered by [`crate::graph::cache::cache_key`].
#[must_use]
pub fn denoise_key_ext(m: &NoiseModel) -> Vec<u8> {
    let mut h = blake3::Hasher::new();
    for v in m.a.iter().chain(&m.b).chain(&m.wb) {
        h.update(&v.to_le_bytes());
    }
    h.update(&m.valid_bins);
    h.update(&[u8::from(m.fallback)]);
    h.update(m.impl_version.as_bytes());
    h.finalize().as_bytes().to_vec()
}

/// The single f32 input of a detail node and its pyramid level.
fn detail_input<'a>(id: NodeId, input: &NodeInput<'a>) -> Result<(&'a Arc<[f32]>, u8), ExecError> {
    if input.cancel.is_cancelled() {
        return Err(ExecError::Cancelled);
    }
    match input.inputs {
        [entry] => match &entry.payload {
            CachePayload::Cpu(data) => Ok((data, entry.level)),
            _ => Err(ExecError::Other(format!("{} needs f32 input", id.0))),
        },
        _ => Err(ExecError::Other(format!(
            "{} needs exactly one input",
            id.0
        ))),
    }
}

/// Frame size and channel count of a `len`-float buffer: `roi` itself, or N04's half-size frame
/// (2×2 Bayer, 3×3 X-Trans with phase 0..3), which is smaller than `roi`.
// shortcut: entries carry no dimensions, so they are derived from `len`; put them on `CacheEntry`
// if an X-Trans frame ever turns out ambiguous.
fn frame_of(len: usize, roi: Roi, channels: &[usize]) -> Result<(u32, u32, usize), ExecError> {
    let fits = |w: u32, h: u32, c: usize| w as usize * h as usize * c == len;
    if let Some(&c) = channels.iter().find(|&&c| fits(roi.w, roi.h, c)) {
        return Ok((roi.w, roi.h, c));
    }
    let sides = |n: u32| {
        [(2, 0), (3, 0), (3, 1), (3, 2)].map(|(step, phase)| (step, n.saturating_sub(phase) / step))
    };
    let mut found = None;
    for &c in channels {
        for (step_x, w) in sides(roi.w) {
            for (step_y, h) in sides(roi.h) {
                if step_x == step_y
                    && fits(w, h, c)
                    && found.replace((w, h, c)).is_some_and(|f| f != (w, h, c))
                {
                    return Err(ExecError::Other("ambiguous half-size frame".into()));
                }
            }
        }
    }
    found.ok_or_else(|| ExecError::Other(format!("{len} floats do not match the roi")))
}

fn detail_entry(id: NodeId, data: Arc<[f32]>, level: u8) -> CacheEntry {
    let bytes = size_of_val(&*data) as u64;
    CacheEntry::new(CachePayload::Cpu(data), bytes, id, level, String::new())
}

fn rgb_of(src: &[f32], channels: usize) -> Vec<[f32; 3]> {
    src.chunks_exact(channels)
        .map(|c| [c[0], c[1], c[2]])
        .collect()
}

fn with_rgb(src: &[f32], channels: usize, rgb: &[[f32; 3]]) -> Arc<[f32]> {
    let mut out = src.to_vec();
    for (o, v) in out.chunks_exact_mut(channels).zip(rgb) {
        o[..3].copy_from_slice(v);
    }
    out.into()
}

/// N04N — classic denoise of camera RGB (N04 RGBA keeps its clip mask in A). The noise model is
/// estimated once per source and injected, never per tile (REQ-P09-13).
pub struct DenoiseNode {
    model: NoiseModel,
    cfa: Option<CfaKind>,
}

impl DenoiseNode {
    /// `cfa`: sensor pattern of the source, `None` for RGB sources. The demosaic algorithm follows
    /// from it, so N04's cache key already covers every input of the choice (CHG-0055).
    #[must_use]
    pub fn new(model: NoiseModel, cfa: Option<CfaKind>) -> Self {
        Self { model, cfa }
    }
}

impl NodeExec for DenoiseNode {
    fn id(&self) -> NodeId {
        NodeId("N04N")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let (src, level) = detail_input(self.id(), &input)?;
        // Same resolution as N04, hence the requested level, not the entry's. The half-size first
        // frame is not told apart: it only picks the slightly stronger RCD gains for one preview.
        let algo = self
            .cfa
            .map(|cfa| resolve_algo(p.demosaic.method, cfa, input.quality, input.level, false).0);
        let resolved =
            DenoiseResolved::from_params(&p.denoise, u32::from(level), self.model.clone(), algo);
        if resolved.is_identity() {
            return Ok(detail_entry(self.id(), Arc::clone(src), level));
        }
        let (w, h, channels) = frame_of(src.len(), input.roi, &[4, 3])?;
        let mut rgb = rgb_of(src, channels);
        // No AI backend yet: `mode = ai` runs classic; the app reports it, see
        // `DevelopExecutor::ai_denoise_unavailable` (REQ-P09-12).
        // shortcut: cancel is only checked before the filter; check per scale if it gets slow.
        run_denoise(
            p.denoise.mode,
            None,
            &resolved,
            p.denoise.ai_strength,
            &mut rgb,
            w,
            h,
        );
        Ok(detail_entry(
            self.id(),
            with_rgb(src, channels, &rgb),
            level,
        ))
    }
}

/// N10D — capture sharpening on perceptual luma (working RGB).
pub struct SharpenNode;

impl NodeExec for SharpenNode {
    fn id(&self) -> NodeId {
        NodeId("N10D")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let (src, level) = detail_input(self.id(), &input)?;
        let s = &p.sharpen;
        // Negative values cannot occur in a validated sidecar; treat them as 0.
        let int = |v: i16| u32::try_from(v).unwrap_or(0);
        let Some(resolved) = SharpenResolved::from_params(
            int(s.amount),
            s.radius,
            int(s.detail),
            int(s.mask),
            u32::from(level),
        ) else {
            return Ok(detail_entry(self.id(), Arc::clone(src), level));
        };
        let (w, h, _) = frame_of(src.len(), input.roi, &[3])?;
        let mut rgb = rgb_of(src, 3);
        resolved.apply_cpu_with(
            &mut rgb,
            w as usize,
            h as usize,
            |x| perceptual_luma(&DRT_V1, x),
            |v| perceptual_luma_inv(&DRT_V1, v),
        );
        Ok(detail_entry(self.id(), with_rgb(src, 3, &rgb), level))
    }
}
