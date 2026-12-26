//! SPEC-M01 T-M01-05 — raster nét cọ, CPU f32 tham chiếu (REQ-M01-08, plan §2.3).
//!
//! Dab nằm ở khung O (đơn vị ℓ), sinh một lần cho mọi level. Raster chia ô 32²: mỗi ô lọc dab rồi
//! duyệt theo đúng thứ tự nét và thứ tự dab, nên kết quả không phụ thuộc số luồng hay ROI.

use rayon::prelude::*;

use super::auto_mask::AutoMask;
use super::coord::{CoordMap, RenderRegion};
use super::stroke_codec::{decode, decode_raster};
use crate::params::mask::{MaskError, PressureMap, RasterData, Stroke, UvO};

/// Cạnh ô raster (px ở level render).
const TILE: u32 = 32;
/// Trần dab mỗi nét: chặn sidecar hỏng/độc hại làm cạn bộ nhớ (≥ 500 000 px đường cọ).
const MAX_DABS: usize = 1 << 20;
/// Số đoạn thẳng tối đa thay cho một đoạn cong giữa hai điểm nét.
const MAX_PIECES: f64 = 64.0;

/// Ảnh guide trung tính (Oklab f32) — độc lập develop (REQ-M01-09).
pub trait GuideSource: Send + Sync {
    /// # Errors
    /// Guide không đọc được ở `region`.
    fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError>;
}

pub trait StrokeRasterizer {
    /// Raster R16 (0..=65535) của danh sách nét theo đúng thứ tự (REQ-M01-08).
    ///
    /// # Errors
    /// Nét không giải mã được, vượt giới hạn, hoặc thiếu guide hợp lệ khi bật Auto Mask.
    fn rasterize(
        &self,
        strokes: &[Stroke],
        region: RenderRegion,
        map: &dyn CoordMap,
        guide: Option<&dyn GuideSource>,
    ) -> Result<Vec<u16>, MaskError>;
}

/// Một dab ở khung O, đơn vị ℓ; `flow` đã nhân áp lực.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dab {
    pub c: [f32; 2],
    pub r: f32,
    pub flow: f32,
}

/// Chuỗi dab của một nét: Catmull-Rom centripetal qua các điểm, cách nhau theo cung
/// `max(0,1·r_eff, 0,5 px L0)`. `o` = [`CoordMap::o_pixel_size`].
///
/// # Errors
/// `pts` không giải mã được, hoặc nét cần hơn 2²⁰ dab.
#[allow(clippy::cast_possible_truncation)] // dab lưu f32 như `DabGpu`
pub fn dabs(stroke: &Stroke, o: [u32; 2]) -> Result<Vec<Dab>, MaskError> {
    let (by_size, by_flow) = match stroke.pressure {
        PressureMap::None => (false, false),
        PressureMap::Size => (true, false),
        PressureMap::Flow => (false, true),
        PressureMap::SizeFlow => (true, true),
    };
    let long = f64::from(o[0].max(o[1]));
    let r_eff = |p: f64| f64::from(stroke.r) * if by_size { 0.2 + 0.8 * p } else { 1.0 };
    let step = |p: f64| (0.1 * r_eff(p) * long).max(0.5);
    let dab = |[x, y, p]: [f64; 3]| Dab {
        c: [(x / long) as f32, (y / long) as f32],
        r: r_eff(p) as f32,
        flow: (f64::from(stroke.flow) * if by_flow { p } else { 1.0 }) as f32,
    };

    let path = flatten(&points(stroke, o)?);
    let mut out = vec![dab(path[0])];
    let mut need = step(path[0][2]);
    for w in path.windows(2) {
        let len = dist(w[0], w[1]);
        let mut at = 0.0;
        while at + need <= len {
            at += need;
            let p = lerp(w[0], w[1], at / len);
            if out.len() == MAX_DABS {
                return Err(MaskError::InvalidArg {
                    path: "/pts".into(),
                    reason: "too many dabs".into(),
                    max: Some(MAX_DABS as u64),
                });
            }
            out.push(dab(p));
            need = step(p[2]);
        }
        need -= len - at;
    }
    Ok(out)
}

/// Điểm nét `[x, y, áp lực]` (px L0 khung O); điểm trùng vị trí gộp lại, giữ áp lực lớn nhất.
fn points(stroke: &Stroke, o: [u32; 2]) -> Result<Vec<[f64; 3]>, MaskError> {
    let q = decode(&stroke.pts).map_err(|e| MaskError::StrokeDecode(e.to_string()))?;
    let mut pts: Vec<[f64; 3]> = Vec::with_capacity(q.points.len());
    for p in &q.points {
        let v = [
            f64::from(p.x) / 65535.0 * f64::from(o[0]),
            f64::from(p.y) / 65535.0 * f64::from(o[1]),
            f64::from(p.p) / 255.0,
        ];
        match pts.last_mut() {
            Some(l) if l[..2] == v[..2] => l[2] = l[2].max(v[2]),
            _ => pts.push(v),
        }
    }
    Ok(pts)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Catmull-Rom centripetal (Barry–Goldman) → đường gấp khúc ~2 px; áp lực nội suy tuyến tính.
/// Hai đầu dùng điểm đối xứng.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)] // 1 ≤ n ≤ 64; ký hiệu Barry–Goldman
fn flatten(pts: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let mut out = vec![pts[0]];
    for (i, w) in pts.windows(2).enumerate() {
        let (b, c) = (w[0], w[1]);
        let a = if i > 0 { pts[i - 1] } else { lerp(c, b, 2.0) };
        let d = pts.get(i + 2).copied().unwrap_or_else(|| lerp(b, c, 2.0));
        let t1 = dist(a, b).sqrt();
        let t2 = t1 + dist(b, c).sqrt();
        let t3 = t2 + dist(c, d).sqrt();
        let n = (dist(b, c) / 2.0).ceil().clamp(1.0, MAX_PIECES);
        for k in 1..=n as u32 {
            let s = f64::from(k) / n;
            let t = t1 + (t2 - t1) * s;
            let ab = lerp(a, b, t / t1);
            let bc = lerp(b, c, s);
            let cd = lerp(c, d, (t - t2) / (t3 - t2));
            let abc = lerp(ab, bc, t / t2);
            let bcd = lerp(bc, cd, (t - t1) / (t3 - t1));
            let p = lerp(abc, bcd, s);
            out.push([p[0], p[1], bc[2]]);
        }
    }
    out
}

/// Bộ raster CPU. `base` = `raster` của thành phần đã Gộp nét, làm α khởi đầu A₀ (REQ-M01-18).
#[derive(Debug, Clone, Copy, Default)]
pub struct CpuStrokes<'a> {
    pub base: Option<&'a RasterData>,
}

/// Một nét đã sinh dab; `bbox` = `[x0, y0, x1, y1]` (ℓ).
struct Layer<'a> {
    stroke: &'a Stroke,
    dabs: Vec<PreparedDab>,
    bbox: [f32; 4],
}

struct PreparedDab {
    dab: Dab,
    reference: Option<[f32; 3]>,
}

impl StrokeRasterizer for CpuStrokes<'_> {
    fn rasterize(
        &self,
        strokes: &[Stroke],
        region: RenderRegion,
        map: &dyn CoordMap,
        guide: Option<&dyn GuideSource>,
    ) -> Result<Vec<u16>, MaskError> {
        let auto = if let Some(i) = strokes.iter().position(|s| s.auto_mask) {
            let guide = guide.ok_or_else(|| MaskError::InvalidArg {
                path: format!("/strokes/{i}/auto_mask"),
                reason: "auto mask requires a neutral guide".into(),
                max: None,
            })?;
            Some(AutoMask::new(guide, map)?)
        } else {
            None
        };
        let o = map.o_pixel_size();
        let scale = unit(o)([1.0, 1.0]);
        let layers = strokes
            .par_iter()
            .map(|stroke| {
                let dabs = dabs(stroke, o)?;
                let guide = auto.as_ref().filter(|_| stroke.auto_mask);
                let mut prepared = Vec::with_capacity(dabs.len());
                let mut bbox = EMPTY;
                for d in dabs {
                    let reference = if let Some(guide) = guide {
                        // Dab dùng đơn vị ℓ, guide cần tâm chuẩn hóa theo từng cạnh khung O.
                        let center = std::array::from_fn(|axis| d.c[axis] / scale[axis]);
                        let Some(color) = guide.reference(center)? else {
                            continue;
                        };
                        Some(color)
                    } else {
                        None
                    };
                    bbox = grow(
                        bbox,
                        [d.c[0] - d.r, d.c[1] - d.r],
                        [d.c[0] + d.r, d.c[1] + d.r],
                    );
                    prepared.push(PreparedDab { dab: d, reference });
                }
                Ok(Layer {
                    stroke,
                    dabs: prepared,
                    bbox,
                })
            })
            .collect::<Result<Vec<_>, MaskError>>()?;
        let base = match self.base {
            Some(r) => {
                let px = decode_raster(r.w, r.h, &r.data)
                    .map_err(|e| MaskError::StrokeDecode(e.to_string()))?;
                Some((r, px))
            }
            None => None,
        };

        let width = region.w as usize;
        let mut out = vec![0u16; width * region.h as usize];
        out.par_chunks_mut((width * TILE as usize).max(1))
            .zip(0..region.h.div_ceil(TILE))
            .try_for_each(|(rows, j)| {
                for i in 0..region.w.div_ceil(TILE) {
                    let tile = tile(region, i, j);
                    let Some(a) = raster_tile(&layers, base.as_ref(), tile, map, auto.as_ref())?
                    else {
                        continue;
                    };
                    let x = (i * TILE) as usize;
                    for (dst, src) in rows.chunks_mut(width).zip(a.chunks(tile.w as usize)) {
                        for (d, a) in dst[x..].iter_mut().zip(src) {
                            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                            // `as` bão hòa về 0..=65535
                            let q = (a * 65535.0).round() as u16;
                            *d = q;
                        }
                    }
                }
                Ok(())
            })?;
        Ok(out)
    }
}

/// α của một ô; `None` khi ô không có gì để vẽ (α ≡ 0).
#[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^23
fn raster_tile(
    layers: &[Layer],
    base: Option<&(&RasterData, Vec<u8>)>,
    tile: RenderRegion,
    map: &dyn CoordMap,
    auto: Option<&AutoMask<'_>>,
) -> Result<Option<Vec<f32>>, MaskError> {
    let bounds = tile_bounds(tile, map);
    let hits: Vec<_> = layers
        .iter()
        .filter(|l| {
            l.bbox[0] <= bounds[2]
                && l.bbox[2] >= bounds[0]
                && l.bbox[1] <= bounds[3]
                && l.bbox[3] >= bounds[1]
        })
        .map(|l| {
            let dabs: Vec<_> = l.dabs.iter().filter(|d| reaches(&d.dab, bounds)).collect();
            (l.stroke, dabs)
        })
        .filter(|(_, d)| !d.is_empty())
        .collect();
    if hits.is_empty() && base.is_none() {
        return Ok(None);
    }
    let guide = auto
        .filter(|_| hits.iter().any(|(stroke, _)| stroke.auto_mask))
        .map(|g| g.pixels(tile))
        .transpose()?;
    let u: Vec<UvO> = pixels(tile).map(|px| map.s_to_o(tile.level, px)).collect();
    let mut a: Vec<f32> = match base {
        Some((r, px)) => u.iter().map(|&u| bilinear(r, px, u)).collect(),
        None => vec![0.0; u.len()],
    };
    let size = map.o_pixel_size();
    let to_l = unit(size);
    let pos: Vec<[f32; 2]> = u.iter().map(|&u| to_l(u)).collect();
    let level_scale = size[0].max(size[1]) as f32 * 2f32.powi(-i32::from(tile.level));
    let mut acc = vec![0.0f32; pos.len()];
    for (stroke, dabs) in hits {
        acc.fill(0.0);
        for prepared in dabs {
            let d = prepared.dab;
            let guidance = prepared.reference.zip(guide.as_deref());
            let radius_px = d.r * level_scale;
            for (i, (s, &p)) in acc.iter_mut().zip(&pos).enumerate() {
                let d2 = dist2(p, d.c);
                if d2 <= d.r * d.r {
                    let gate = guidance.map_or(1.0, |(c, px)| px[i].weight(c, radius_px));
                    *s += d.flow * weight(d2.sqrt() / d.r, stroke.feather) * gate * (1.0 - *s);
                }
            }
        }
        for (a, s) in a.iter_mut().zip(&acc) {
            let s = s.min(stroke.density);
            *a = if stroke.erase {
                *a * (1.0 - s)
            } else {
                *a + s * (1.0 - *a)
            };
        }
    }
    Ok(Some(a))
}

/// Profile cos của dab, `ρ ∈ [0, 1]` (REQ-M01-08).
fn weight(rho: f32, f: f32) -> f32 {
    if rho <= 1.0 - f {
        1.0
    } else {
        0.5 * (1.0 + (std::f32::consts::PI * (rho - 1.0 + f) / f).cos())
    }
}

/// Vùng nhỏ nhất trong `region` chứa mọi pixel mà `dabs` chạm tới; `None` khi không chạm pixel nào.
/// Vẽ lại đúng vùng này là đủ khi thêm (hoặc bỏ) các dab đó.
#[must_use]
pub fn dirty_rect(dabs: &[Dab], region: RenderRegion, map: &dyn CoordMap) -> Option<RenderRegion> {
    let to_l = unit(map.o_pixel_size());
    let (cols, rows) = (region.w.div_ceil(TILE), region.h.div_ceil(TILE));
    let [x0, y0, x1, y1] = (0..cols * rows)
        .into_par_iter()
        .filter_map(|n| {
            let t = tile(region, n % cols, n / cols);
            let near = reaching(dabs, tile_bounds(t, map));
            if near.is_empty() {
                return None;
            }
            (t.y..t.y + t.h)
                .flat_map(|y| (t.x..t.x + t.w).map(move |x| [x, y]))
                .zip(pixels(t))
                .filter(|&(_, px)| {
                    let p = to_l(map.s_to_o(t.level, px));
                    near.iter().any(|d| dist2(p, d.c) <= d.r * d.r)
                })
                .map(|([x, y], _)| [x, y, x + 1, y + 1])
                .reduce(union)
        })
        .reduce_with(union)?;
    Some(RenderRegion {
        level: region.level,
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

fn union(a: [u32; 4], b: [u32; 4]) -> [u32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn tile(region: RenderRegion, i: u32, j: u32) -> RenderRegion {
    RenderRegion {
        level: region.level,
        x: region.x + i * TILE,
        y: region.y + j * TILE,
        w: TILE.min(region.w - i * TILE),
        h: TILE.min(region.h - j * TILE),
    }
}

/// Tâm pixel của `r`, hàng trước.
#[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^23
fn pixels(r: RenderRegion) -> impl Iterator<Item = [f32; 2]> {
    (r.y..r.y + r.h)
        .flat_map(move |y| (r.x..r.x + r.w).map(move |x| [x as f32 + 0.5, y as f32 + 0.5]))
}

/// `u` khung O → đơn vị ℓ.
#[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^23
fn unit(o: [u32; 2]) -> impl Fn(UvO) -> [f32; 2] {
    let long = o[0].max(o[1]) as f32;
    let k = o.map(|n| n as f32 / long);
    move |u| [u[0] * k[0], u[1] * k[1]]
}

fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    let (x, y) = (a[0] - b[0], a[1] - b[1]);
    x * x + y * y
}

const EMPTY: [f32; 4] = [
    f32::INFINITY,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NEG_INFINITY,
];

fn grow(b: [f32; 4], lo: [f32; 2], hi: [f32; 2]) -> [f32; 4] {
    [
        b[0].min(lo[0]),
        b[1].min(lo[1]),
        b[2].max(hi[0]),
        b[3].max(hi[1]),
    ]
}

/// Khung bao (ℓ) của ô, nới 1 px level. Ánh xạ liên tục, đơn ánh ⇒ cực trị nằm trên biên ô.
#[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^23
fn tile_bounds(t: RenderRegion, map: &dyn CoordMap) -> [f32; 4] {
    let o = map.o_pixel_size();
    let to_l = unit(o);
    let (x1, y1) = (t.x + t.w - 1, t.y + t.h - 1);
    let b = (t.x..=x1)
        .flat_map(|x| [(x, t.y), (x, y1)])
        .chain((t.y..=y1).flat_map(|y| [(t.x, y), (x1, y)]))
        .fold(EMPTY, |b, (x, y)| {
            let p = to_l(map.s_to_o(t.level, [x as f32 + 0.5, y as f32 + 0.5]));
            grow(b, p, p)
        });
    let pad = 2f32.powi(t.level.into()) / o[0].max(o[1]) as f32;
    [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad]
}

/// Các dab chạm khung bao `b`, giữ thứ tự.
fn reaching(dabs: &[Dab], b: [f32; 4]) -> Vec<Dab> {
    dabs.iter().filter(|d| reaches(d, b)).copied().collect()
}

fn reaches(d: &Dab, b: [f32; 4]) -> bool {
    let near = [d.c[0].clamp(b[0], b[2]), d.c[1].clamp(b[1], b[3])];
    dist2(near, d.c) <= d.r * d.r
}

/// A₀ tại `u`: bilinear, tâm texel `(i + ½)/n`, biên kẹp.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // cạnh ≤ 2048, chỉ số đã kẹp
fn bilinear(r: &RasterData, px: &[u8], u: UvO) -> f32 {
    let axis = |u: f32, n: u32| {
        let v = (u * n as f32 - 0.5).clamp(0.0, (n - 1) as f32);
        let i = v as usize;
        (i, (i + 1).min(n as usize - 1), v - v.floor())
    };
    let (x0, x1, tx) = axis(u[0], r.w);
    let (y0, y1, ty) = axis(u[1], r.h);
    let at = |x: usize, y: usize| f32::from(px[y * r.w as usize + x]) / 255.0;
    let row = |y: usize| at(x0, y) + (at(x1, y) - at(x0, y)) * tx;
    row(y0) + (row(y1) - row(y0)) * ty
}
