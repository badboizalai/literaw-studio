//! SPEC-M06 T-M06-07 — ordered linear heal patches in the source pixel grid.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::sync::Arc;

use literaw_retouch::heal::{
    CancelToken, ClassicInpaintParams, CpuHealEngine, HealEngine, HealError, PoissonParams,
    RoiAlpha, RoiImage,
};
use tokio_util::sync::CancellationToken;

use crate::compare::SourceFrame;
use crate::geom::{GeomMap, Orientation};
use crate::graph::cache::{
    CacheBudget, CacheEntry, CacheKey, CachePayload, MemoryNodeCache, NodeCache,
};
use crate::graph::registry::{NodeId, heal_patch_key, roi_intersects};
use crate::graph::{ExecError, Roi};
use crate::mask::coord::{CoordMap, RenderRegion};
use crate::mask::stroke::{CpuStrokes, StrokeRasterizer, dabs};
use crate::params::heal::{HealMode, HealOp, HealShape, parse_heal_op, validate_params_heal};
use crate::params::mask::{PressureMap, Stroke};
use crate::params::{DevelopParams, Geometry};
use crate::tiles::inverse_map::{OpSourceRegion, expand_and_clamp, union_roi};

const PATCH_BYTES: u64 = 256 << 20;
/// Replicated edge pixels around each packed window.
const BORDER: u32 = 2;
const EMPTY: Roi = Roi {
    x: 0,
    y: 0,
    w: 0,
    h: 0,
};

/// One budget per session executor. All entries share the same eviction rank (LRU).
pub(crate) struct HealPatchCache(MemoryNodeCache);

impl Default for HealPatchCache {
    fn default() -> Self {
        Self(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: PATCH_BYTES,
        }))
    }
}

impl HealPatchCache {
    fn get(&self, key: &CacheKey) -> Option<Arc<[u16]>> {
        let entry = self.0.get(key)?;
        if let CachePayload::CpuU16(data) = &entry.payload {
            Some(Arc::clone(data))
        } else {
            None
        }
    }

    fn insert(&self, key: CacheKey, data: Arc<[u16]>) {
        let bytes = size_of_val(data.as_ref()) as u64;
        let _ = self.0.insert(
            key,
            CacheEntry::new(
                CachePayload::CpuU16(data),
                bytes,
                NodeId("N04R"),
                0,
                String::new(),
            ),
        );
    }
}

pub(crate) struct HealPlan {
    frame: GeomMap,
    level: u8,
    ops: Vec<PlannedOp>,
}

/// Whether an op that would render needs classic Remove while the engine is locked (CHG-0076).
pub(crate) fn remove_unavailable(params: &DevelopParams) -> bool {
    let active = |op: HealOp| op.mode == HealMode::Remove && op.enabled && op.opacity > 0.0;
    if !(params.heal.ops.iter()).any(|op| parse_heal_op(op, "").is_ok_and(active)) {
        return false;
    }
    // Ask the engine itself, on one pixel and cancelled, so an unlocked one does no work.
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let image = RoiImage {
        w: 1,
        h: 1,
        px: vec![0.0; 3],
    };
    let hole = RoiAlpha {
        w: 1,
        h: 1,
        a: vec![0.0],
    };
    matches!(
        CpuHealEngine.remove_classic(
            &image,
            &hole,
            "",
            &ClassicInpaintParams::default(),
            &EngineCancel(&cancelled),
        ),
        Err(HealError::InvalidArg { reason, .. }) if reason == "engine_unavailable"
    )
}

struct PlannedOp {
    op: HealOp,
    region: OpSourceRegion,
    target_read: Roi,
    brush: Brush,
    shift: [f64; 2],
    prior: Vec<usize>,
    key: CacheKey,
}

enum Brush {
    Spot { center: [f64; 2], radius: f64 },
    Stroke(Vec<Stroke>),
}

struct Patch {
    key: CacheKey,
    roi: Roi,
    delta: Arc<[u16]>,
}

/// Signed linear RGBA16F deltas (A = 0). Box filtering deltas preserves both untouched pixels
/// and overlapping operations' contributions at the edges of a settled preview pixel.
#[derive(Default)]
pub(crate) struct PatchSet {
    patches: Vec<Patch>,
    resize: Option<((u32, u32), u32)>,
}

impl PatchSet {
    pub(crate) fn key_ext(&self) -> Vec<u8> {
        self.patches.iter().flat_map(|p| p.key.0).collect()
    }

    pub(crate) fn apply(&self, rgba: &mut [f32], roi: Roi) {
        for patch in &self.patches {
            if let Some((dims, step)) = self.resize {
                patch.apply_downsampled(rgba, roi, dims, step);
            } else {
                patch.apply(rgba, roi);
            }
        }
    }
}

impl HealPlan {
    pub(crate) fn new(
        params: &DevelopParams,
        dims: (u32, u32),
        orient: Orientation,
        level: u8,
        mut upstream: CacheKey,
        cancel: &CancellationToken,
    ) -> Result<Self, ExecError> {
        let mut frame = GeomMap::of_image(
            &Geometry::default(),
            &SourceFrame {
                size: dims,
                exif: 1,
                focal_35mm: None,
            },
            None,
        );
        frame.orient = orient;
        let [ow, oh] = frame.o_pixel_size();
        let ops = validate_params_heal(params, (ow, oh)).map_err(engine_error)?;
        // EXIF changes the physical source samples, while N17 crop/lens/user rotation don't.
        let mut h = blake3::Hasher::new();
        h.update(&upstream.0);
        h.update(&dims.0.to_le_bytes());
        h.update(&dims.1.to_le_bytes());
        for row in orient.m {
            h.update(&row.map(i8::cast_unsigned));
        }
        upstream.0 = *h.finalize().as_bytes();

        let step = 1 << level.min(4);
        let size = (dims.0.div_ceil(step), dims.1.div_ceil(step));
        let mut planned = Vec::<PlannedOp>::new();
        for op in ops.into_iter().filter(|op| op.enabled && op.opacity > 0.0) {
            check_cancel(cancel)?;
            let (brush, dst_bbox) = Brush::new(&op, &frame, size, step)?;
            let shift = op.source.as_ref().map_or([0.0; 2], |src| {
                orient.inverse().m.map(|row| {
                    (f64::from(row[0]) * f64::from(src.offset[0])
                        + f64::from(row[1]) * f64::from(src.offset[1]))
                        * f64::from(ow.max(oh))
                        / f64::from(step)
                })
            });
            let (target_read, src_bbox) = match op.mode {
                HealMode::Remove => {
                    let margin = 64u32.div_ceil(step).max(2 * dst_bbox.w.max(dst_bbox.h));
                    let read = expand_and_clamp(dst_bbox, margin, size.0, size.1);
                    (read, read)
                }
                mode => {
                    let halo = u32::from(mode == HealMode::Heal);
                    let read = expand_and_clamp(dst_bbox, halo, size.0, size.1);
                    let source = shifted_bounds(dst_bbox, shift, halo, size);
                    (read, source)
                }
            };
            let region = OpSourceRegion { dst_bbox, src_bbox };
            let prior: Vec<_> = planned
                .iter()
                .enumerate()
                .filter(|(_, prev)| {
                    [target_read, src_bbox].iter().any(|&roi| {
                        [prev.target_read, prev.region.src_bbox]
                            .iter()
                            .any(|&earlier| roi_intersects(roi, earlier))
                    })
                })
                .map(|(i, _)| i)
                .collect();
            let keys: Vec<_> = prior.iter().map(|&i| planned[i].key.0).collect();
            // Typed serialization gives one stable byte sequence for each parsed op, including
            // full precision for normalized radii and source offsets.
            let bytes = serde_json::to_vec(&op).map_err(|e| ExecError::Other(e.to_string()))?;
            let key = CacheKey(heal_patch_key(&upstream.0, &bytes, &keys, None));
            planned.push(PlannedOp {
                op,
                region,
                target_read,
                brush,
                shift,
                prior,
                key,
            });
        }
        Ok(Self {
            frame,
            level,
            ops: planned,
        })
    }

    pub(crate) fn regions(&self) -> Vec<OpSourceRegion> {
        self.ops.iter().map(|op| op.region).collect()
    }

    pub(crate) fn cached_l0(&self, cache: &HealPatchCache, level: u8) -> Option<PatchSet> {
        let patches = self
            .ops
            .iter()
            .map(|op| {
                cache.get(&op.key).map(|delta| Patch {
                    key: op.key,
                    roi: op.region.dst_bbox,
                    delta,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(PatchSet {
            patches,
            resize: Some((self.frame.src_size, 1 << level.min(4))),
        })
    }

    pub(crate) fn resolve(
        &self,
        roi: Roi,
        cache: &HealPatchCache,
        cancel: &CancellationToken,
        mut read: impl FnMut(Roi) -> Result<Vec<f32>, ExecError>,
    ) -> Result<PatchSet, ExecError> {
        // A tile needs patches intersecting its destination, plus earlier writes read by those
        // patches. Follow that chain backwards, then evaluate the selected ops in stored order.
        let mut needed: Vec<_> = self
            .ops
            .iter()
            .map(|op| roi_intersects(op.region.dst_bbox, roi))
            .collect();
        let mut hits = vec![None; self.ops.len()];
        for (i, op) in self.ops.iter().enumerate().rev() {
            if needed[i] {
                hits[i] = cache.get(&op.key);
                if hits[i].is_none() {
                    for &j in &op.prior {
                        needed[j] |= roi_intersects(self.ops[j].region.dst_bbox, op.target_read)
                            || roi_intersects(self.ops[j].region.dst_bbox, op.region.src_bbox);
                    }
                }
            }
        }
        let mut patches: Vec<Patch> = Vec::new();
        for ((op, needed), hit) in self.ops.iter().zip(needed).zip(hits) {
            if !needed {
                continue;
            }
            check_cancel(cancel)?;
            let delta = if let Some(hit) = hit {
                hit
            } else {
                let _span =
                    tracing::debug_span!("heal.patch.compute", level = self.level).entered();
                let delta = op.compute(&self.frame, self.level, cancel, |rect| {
                    let mut data = read(rect)?;
                    for prior in &patches {
                        prior.apply(&mut data, rect);
                    }
                    Ok(data)
                })?;
                check_cancel(cancel)?;
                cache.insert(op.key, Arc::clone(&delta));
                delta
            };
            patches.push(Patch {
                key: op.key,
                roi: op.region.dst_bbox,
                delta,
            });
        }
        patches.retain(|p| roi_intersects(p.roi, roi));
        Ok(PatchSet {
            patches,
            resize: None,
        })
    }
}

impl Brush {
    fn new(
        op: &HealOp,
        frame: &GeomMap,
        size: (u32, u32),
        step: u32,
    ) -> Result<(Self, Roi), ExecError> {
        let oriented = frame.o_pixel_size().map(f64::from);
        let long = oriented[0].max(oriented[1]);
        let project = |uv: [f64; 2]| {
            frame
                .oriented_to_source(uv.map(|v| v.clamp(0.0, 1.0)))
                .map(|s| s.map(|v| v / f64::from(step)))
                .ok_or_else(|| ExecError::Other("N04R target outside source".into()))
        };
        match &op.shape {
            HealShape::Spot { c, r } => {
                let center = project(c.map(f64::from))?;
                let radius = f64::from(*r) * long / f64::from(step);
                Ok((
                    Self::Spot { center, radius },
                    circle_bounds(center, radius, size),
                ))
            }
            HealShape::Stroke { strokes, r } => {
                let mut bounds = EMPTY;
                let mut brush = Vec::new();
                for pts in strokes {
                    let stroke = Stroke {
                        r: *r,
                        feather: op.feather / 100.0,
                        flow: 1.0,
                        density: 1.0,
                        erase: false,
                        auto_mask: false,
                        pressure: PressureMap::default(),
                        pts: pts.clone(),
                    };
                    for dab in dabs(&stroke, frame.o_pixel_size()).map_err(|e| mask_error(&e))? {
                        let center = project(std::array::from_fn(|i| {
                            f64::from(dab.c[i]) * long / oriented[i]
                        }))?;
                        let radius = f64::from(dab.r) * long / f64::from(step);
                        bounds = union_roi(bounds, circle_bounds(center, radius, size));
                    }
                    brush.push(stroke);
                }
                Ok((Self::Stroke(brush), bounds))
            }
        }
    }

    fn raster(
        &self,
        roi: Roi,
        frame: &GeomMap,
        level: u8,
        op: &HealOp,
    ) -> Result<Vec<f32>, ExecError> {
        match self {
            Self::Spot { center, radius } => {
                let feather = f64::from(op.feather) / 100.0;
                Ok(pixels(roi)
                    .map(|[x, y]| {
                        let t = (f64::from(x) + 0.5 - center[0])
                            .hypot(f64::from(y) + 0.5 - center[1])
                            / radius;
                        let weight = if t > 1.0 {
                            0.0
                        } else if t <= 1.0 - feather {
                            1.0
                        } else {
                            0.5 * (1.0
                                + (std::f64::consts::PI * (t - 1.0 + feather) / feather).cos())
                        };
                        weight as f32 * op.opacity
                    })
                    .collect())
            }
            Self::Stroke(strokes) => {
                let Roi { x, y, w, h } = roi;
                Ok(CpuStrokes::default()
                    .rasterize(strokes, RenderRegion { level, x, y, w, h }, frame, None)
                    .map_err(|e| mask_error(&e))?
                    .into_iter()
                    .map(|v| f32::from(v) / 65535.0 * op.opacity)
                    .collect())
            }
        }
    }
}

impl PlannedOp {
    fn compute(
        &self,
        frame: &GeomMap,
        level: u8,
        cancel: &CancellationToken,
        mut read: impl FnMut(Roi) -> Result<Vec<f32>, ExecError>,
    ) -> Result<Arc<[u16]>, ExecError> {
        let dst = self.region.dst_bbox;
        let src = self.region.src_bbox;
        let target = self.target_read;
        let brush = self.brush.raster(dst, frame, level, &self.op)?;
        if brush.iter().all(|&a| a == 0.0) {
            return Ok(vec![0; brush.len() * 4].into());
        }
        let target_pixels = read(target)?;
        let (image, target_origin, offset) = if self.op.mode == HealMode::Remove {
            let px = target_pixels
                .chunks_exact(4)
                .flat_map(|p| p[..3].iter().copied())
                .collect();
            (
                RoiImage {
                    w: target.w,
                    h: target.h,
                    px,
                },
                [0, 0],
                [0.0, 0.0],
            )
        } else {
            if src.w == 0 || src.h == 0 {
                return Err(ExecError::Other("N04R source outside image".into()));
            }
            // The engine only sees the packed windows, so check the real image bounds here. One
            // pixel of slack covers brush edges and preview rounding.
            let step = 1 << level.min(4);
            let last = [frame.src_size.0, frame.src_size.1].map(|n| f64::from(n.div_ceil(step)));
            let inside =
                |v: u32, i: usize| (-1.0..=last[i]).contains(&(f64::from(v) + self.shift[i]));
            if pixels(dst)
                .zip(&brush)
                .any(|([x, y], &a)| a > 0.0 && !(inside(x, 0) && inside(y, 1)))
            {
                return Err(ExecError::Other("N04R source outside image".into()));
            }
            // Lay two small source windows side by side. The replicated border covers that slack
            // plus Poisson's stencil, and keeps distant sources out of tile RAM.
            let src_origin = [target.w + 3 * BORDER, BORDER];
            let w = target.w + src.w + 4 * BORDER;
            let h = target.h.max(src.h) + 2 * BORDER;
            let mut image = RoiImage {
                w,
                h,
                px: vec![0.0; w as usize * h as usize * 3],
            };
            pack_window(&mut image, &target_pixels, target, [BORDER; 2]);
            pack_window(&mut image, &read(src)?, src, src_origin);
            let offset = [0, 1].map(|i| {
                (self.shift[i] + f64::from([target.x, target.y][i]) - f64::from([src.x, src.y][i])
                    + f64::from(src_origin[i] - BORDER)) as f32
            });
            (image, [BORDER; 2], offset)
        };

        let local_dst = Roi {
            x: dst.x - target.x + target_origin[0],
            y: dst.y - target.y + target_origin[1],
            ..dst
        };
        let mut alpha = RoiAlpha {
            w: image.w,
            h: image.h,
            a: vec![0.0; image.w as usize * image.h as usize],
        };
        for ([x, y], a) in pixels(local_dst).zip(brush) {
            alpha.a[index(image.w, x, y)] = a;
        }
        let engine = CpuHealEngine;
        let cancel = EngineCancel(cancel);
        let edited = match self.op.mode {
            HealMode::Clone => engine.clone(&image, &alpha, offset),
            HealMode::Heal => {
                engine.heal(&image, &alpha, offset, &PoissonParams::default(), &cancel)
            }
            HealMode::Remove => engine.remove_classic(
                &image,
                &alpha,
                &self.op.id,
                &ClassicInpaintParams::default(),
                &cancel,
            ),
        }
        .map_err(engine_error)?;
        Ok(pixels(local_dst)
            .flat_map(|[x, y]| {
                let i = 3 * index(image.w, x, y);
                [
                    pack_f16(edited.px[i] - image.px[i]),
                    pack_f16(edited.px[i + 1] - image.px[i + 1]),
                    pack_f16(edited.px[i + 2] - image.px[i + 2]),
                    0,
                ]
            })
            .collect::<Vec<_>>()
            .into())
    }
}

impl Patch {
    fn apply(&self, rgba: &mut [f32], roi: Roi) {
        let area = intersection(self.roi, roi);
        for [x, y] in pixels(area) {
            let src = 4 * index(self.roi.w, x - self.roi.x, y - self.roi.y);
            let dst = 4 * index(roi.w, x - roi.x, y - roi.y);
            for (value, &bits) in rgba[dst..dst + 3].iter_mut().zip(&self.delta[src..src + 3]) {
                if bits & 0x7fff != 0 {
                    *value += unpack_f16(bits);
                }
            }
        }
    }

    fn apply_downsampled(&self, rgba: &mut [f32], roi: Roi, dims: (u32, u32), step: u32) {
        let r = self.roi;
        let area = intersection(
            Roi {
                x: r.x / step,
                y: r.y / step,
                w: (r.x + r.w).div_ceil(step) - r.x / step,
                h: (r.y + r.h).div_ceil(step) - r.y / step,
            },
            roi,
        );
        for [x, y] in pixels(area) {
            let mut sum = [0.0; 3];
            for dy in 0..step {
                for dx in 0..step {
                    // Same edge replication as the P11 2× box pyramid.
                    let sx = (x * step + dx).min(dims.0 - 1);
                    let sy = (y * step + dy).min(dims.1 - 1);
                    if sx >= r.x && sx < r.x + r.w && sy >= r.y && sy < r.y + r.h {
                        let i = 4 * index(r.w, sx - r.x, sy - r.y);
                        for (s, &v) in sum.iter_mut().zip(&self.delta[i..i + 3]) {
                            *s += f64::from(unpack_f16(v));
                        }
                    }
                }
            }
            let i = 4 * index(roi.w, x - roi.x, y - roi.y);
            for (value, delta) in rgba[i..i + 3].iter_mut().zip(sum) {
                *value += (delta / f64::from(step * step)) as f32;
            }
        }
    }
}

fn pack_window(image: &mut RoiImage, rgba: &[f32], roi: Roi, origin: [u32; 2]) {
    for y in 0..roi.h + 2 * BORDER {
        for x in 0..roi.w + 2 * BORDER {
            let src = 4 * index(
                roi.w,
                x.saturating_sub(BORDER).min(roi.w - 1),
                y.saturating_sub(BORDER).min(roi.h - 1),
            );
            let dst = 3 * index(image.w, origin[0] + x - BORDER, origin[1] + y - BORDER);
            image.px[dst..dst + 3].copy_from_slice(&rgba[src..src + 3]);
        }
    }
}

fn intersection(a: Roi, b: Roi) -> Roi {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    Roi {
        x,
        y,
        w: (a.x + a.w).min(b.x + b.w).saturating_sub(x),
        h: (a.y + a.h).min(b.y + b.h).saturating_sub(y),
    }
}

fn circle_bounds([x, y]: [f64; 2], r: f64, size: (u32, u32)) -> Roi {
    bounds([x - r, y - r], [x + r, y + r], size)
}

fn shifted_bounds(r: Roi, [dx, dy]: [f64; 2], pad: u32, size: (u32, u32)) -> Roi {
    let pad = f64::from(pad);
    bounds(
        [f64::from(r.x) + dx - pad, f64::from(r.y) + dy - pad],
        [
            f64::from(r.x + r.w) + dx + pad,
            f64::from(r.y + r.h) + dy + pad,
        ],
        size,
    )
}

fn bounds(lo: [f64; 2], hi: [f64; 2], size: (u32, u32)) -> Roi {
    let x = (lo[0].floor() as u32).min(size.0);
    let y = (lo[1].floor() as u32).min(size.1);
    Roi {
        x,
        y,
        w: (hi[0].ceil() as u32).min(size.0) - x,
        h: (hi[1].ceil() as u32).min(size.1) - y,
    }
}

fn pixels(r: Roi) -> impl Iterator<Item = [u32; 2]> {
    (r.y..r.y + r.h).flat_map(move |y| (r.x..r.x + r.w).map(move |x| [x, y]))
}

fn index(w: u32, x: u32, y: u32) -> usize {
    y as usize * w as usize + x as usize
}

fn pack_f16(v: f32) -> u16 {
    // Shift the exponent bias; round the 13 discarded bits to nearest even.
    let bits = (v.abs().min(65504.0) * 2f32.powi(-112)).to_bits();
    let round = 0x0fff + ((bits >> 13) & 1);
    ((bits + round) >> 13) as u16 | ((v.to_bits() >> 16) as u16 & 0x8000)
}

fn unpack_f16(bits: u16) -> f32 {
    let magnitude = u32::from(bits & 0x7fff) << 13;
    let sign = u32::from(bits & 0x8000) << 16;
    f32::from_bits(sign | magnitude) * 2f32.powi(112)
}

struct EngineCancel<'a>(&'a CancellationToken);

impl CancelToken for EngineCancel<'_> {
    fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

fn check_cancel(cancel: &CancellationToken) -> Result<(), ExecError> {
    if cancel.is_cancelled() {
        Err(ExecError::Cancelled)
    } else {
        Ok(())
    }
}

fn engine_error(err: HealError) -> ExecError {
    match err {
        HealError::Cancelled => ExecError::Cancelled,
        HealError::Oom => ExecError::Oom,
        e @ HealError::InvalidArg { .. } => ExecError::Other(e.to_string()),
    }
}

fn mask_error(err: &crate::params::mask::MaskError) -> ExecError {
    ExecError::Other(err.to_string())
}
