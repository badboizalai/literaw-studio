//! Prepared R05 warp shared by the N15 CPU reference and the WGSL tile pass.
#![allow(
    clippy::cast_possible_truncation, // pixel coordinates/coefficients at the GPU boundary
    clippy::cast_precision_loss, // image and grid indices are below 2^24
    clippy::cast_sign_loss, // pixel coordinates are clamped before indexing
)]

use literaw_gpu::nodes::demosaic::wgpu;
use literaw_gpu::nodes::retouch_liquify::{
    LiquifyGpuError, MAX_TILE_FACES, ManualSource, Warp, WarpFace, WarpInput,
};
use literaw_retouch::liquify::{
    FaceFrame, FieldGrid, FieldSpline, MANUAL_MAX_GRID_SIDE, ManualGrid, V2, WarpUniforms,
    compose_inverse, jacobian_ok,
};

use crate::graph::Roi;
use crate::nodes::demosaic::Quality;

#[derive(Clone, Copy)]
pub enum WarpFilter {
    Bilinear,
    Lanczos2,
}

impl From<Quality> for WarpFilter {
    fn from(quality: Quality) -> Self {
        match quality {
            Quality::Interactive => Self::Bilinear,
            Quality::Settled | Quality::Export => Self::Lanczos2,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LiquifyWarpError {
    #[error("invalid liquify grid, image size or tile rectangle")]
    Input,
    #[error("liquify warp has a Jacobian outside the accepted range")]
    Jacobian,
    #[error("liquify tile intersects more than {MAX_TILE_FACES} face fields")]
    TileFaces,
    #[error(transparent)]
    Gpu(#[from] LiquifyGpuError),
}

struct FaceWarp {
    frame: FaceFrame,
    spline: FieldSpline,
    n: u16,
    bound: f64,
    extent: V2,
}

pub struct LiquifyWarp {
    faces: Vec<FaceWarp>,
    manual: Option<ManualGrid>,
    manual_bound: f64,
    long_edge: f64,
    size: [u32; 2],
    key: [u8; 32],
}

#[derive(Clone, Copy)]
pub struct GpuTile<'a> {
    pub source: Roi,
    pub output: Roi,
    pub level: u8,
    pub filter: WarpFilter,
    /// Optional GPU buffer containing the same accepted manual grid used to prepare the warp.
    pub manual: Option<&'a wgpu::Buffer>,
}

impl LiquifyWarp {
    /// Prepares approved L0 inverse grids. All coordinates are in source space before N17.
    /// Face order is deterministic by ID; a manual grid composes before the faces in inverse space.
    ///
    /// # Errors
    /// Returns an error for invalid geometry or when the sampled field fails the fold guard.
    pub fn new(
        faces: &[(&str, &FieldGrid)],
        manual: Option<&ManualGrid>,
        size: [u32; 2],
    ) -> Result<Self, LiquifyWarpError> {
        if size.contains(&0) {
            return Err(LiquifyWarpError::Input);
        }
        let mut sorted = faces.to_vec();
        sorted.sort_by_key(|(id, _)| *id);
        if sorted.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err(LiquifyWarpError::Input);
        }
        let mut key = blake3::Hasher::new();
        key.update(bytemuck::bytes_of(&size));
        let mut faces = Vec::with_capacity(sorted.len());
        for (_, grid) in sorted {
            let frame = grid.frame;
            if grid.n < 2
                || grid.u.len() != usize::from(grid.n).pow(2)
                || !grid.u.iter().flatten().copied().all(f32::is_finite)
                || !valid_frame(frame)
            {
                return Err(LiquifyWarpError::Input);
            }
            if grid.u.iter().all(|&[x, y]| x == 0.0 && y == 0.0) {
                continue;
            }
            if !jacobian_ok(grid) {
                return Err(LiquifyWarpError::Jacobian);
            }
            key.update(b"face");
            key.update(&grid.n.to_le_bytes());
            key.update(bytemuck::bytes_of(&[
                frame.c.x,
                frame.c.y,
                frame.x_hat.x,
                frame.x_hat.y,
                frame.y_hat.x,
                frame.y_hat.y,
                frame.w,
                frame.h,
            ]));
            key.update(bytemuck::cast_slice(&grid.u));
            let spline = FieldSpline::new(grid);
            // The spline weights are nonnegative and sum to one. The CHG-0102 weight is in
            // [0, 1], so the largest coefficient norm gives a conservative displacement bound.
            let bound = spline
                .coefficients()
                .iter()
                .map(|c| c.norm())
                .fold(0.0, f64::max);
            let x = frame.x_hat * (1.1 * frame.w);
            let y = frame.y_hat * (0.9 * frame.h);
            let extent = V2::new(x.x.hypot(y.x), x.y.hypot(y.y));
            faces.push(FaceWarp {
                frame,
                spline,
                n: grid.n,
                bound,
                extent,
            });
        }
        let long_edge = f64::from(size[0].max(size[1]));
        if let Some(m) = manual
            && (!(1..=MANUAL_MAX_GRID_SIDE).contains(&m.w)
                || !(1..=MANUAL_MAX_GRID_SIDE).contains(&m.h)
                || m.u.len() != usize::from(m.w) * usize::from(m.h)
                || !m.u.iter().flatten().copied().all(f32::is_finite))
        {
            return Err(LiquifyWarpError::Input);
        }
        let manual = manual.filter(|m| !m.is_zero());
        let mut manual_bound = 0.0;
        if let Some(m) = manual {
            if !m.jacobian_ok() {
                return Err(LiquifyWarpError::Jacobian);
            }
            key.update(b"manual");
            key.update(bytemuck::bytes_of(&[m.w, m.h]));
            key.update(bytemuck::cast_slice(&m.u));
            manual_bound =
                m.u.iter()
                    .map(|&[x, y]| f64::from(x).hypot(f64::from(y)))
                    .fold(0.0, f64::max)
                    * long_edge;
        }
        let warp = Self {
            faces,
            manual: manual.cloned(),
            manual_bound,
            long_edge,
            size,
            key: *key.finalize().as_bytes(),
        };
        if (warp.faces.len() > 1 || (warp.manual.is_some() && !warp.faces.is_empty()))
            && !warp.composition_ok()
        {
            return Err(LiquifyWarpError::Jacobian);
        }
        Ok(warp)
    }

    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.faces.is_empty() && self.manual.is_none()
    }

    #[must_use]
    pub const fn key(&self) -> &[u8; 32] {
        &self.key
    }

    /// Conservative source halo, in pixels at the requested pyramid level.
    #[must_use]
    pub fn halo(&self, level: u8) -> u32 {
        if self.is_identity() {
            return 0;
        }
        let bound = self.faces.iter().map(|f| f.bound).sum::<f64>() + self.manual_bound;
        ((bound / scale(level)).ceil() as u32).saturating_add(3)
    }

    /// Inverse displacement in pixels at `level` for a destination pixel center.
    #[must_use]
    pub fn displacement(&self, pixel: V2, level: u8) -> V2 {
        let base = pixel * scale(level);
        (self.inverse_l0(base, &self.faces.iter()) - base) * scale(level).recip()
    }

    fn inverse_l0<'a>(
        &self,
        pixel: V2,
        faces: &(impl Iterator<Item = &'a FaceWarp> + Clone),
    ) -> V2 {
        compose_inverse(pixel, self.long_edge, self.manual.as_ref(), |p| {
            faces
                .clone()
                .fold(V2::default(), |sum, face| sum + face.spline.displacement(p))
        })
    }

    fn composition_ok(&self) -> bool {
        // Sample each affected ellipse's bounding box plus the maximum travel of the manual grid.
        // A single already-checked grid needs no additional sampling.
        self.faces.iter().all(|face| {
            let w = 1.1 * face.frame.w + self.manual_bound;
            let h = 0.9 * face.frame.h + self.manual_bound;
            let step = 0.001;
            let ex = V2::new(step, 0.0);
            let ey = V2::new(0.0, step);
            (0..257).all(|y| {
                (0..257).all(|x| {
                    let local = |i| f64::from(i) / 128.0 - 1.0;
                    let p = face.frame.c
                        + face.frame.x_hat * (w * local(x))
                        + face.frame.y_hat * (h * local(y));
                    let inverse = |v| self.inverse_l0(v, &self.faces.iter());
                    let dx = (inverse(p + ex) - inverse(p - ex)) * (0.5 / step);
                    let dy = (inverse(p + ey) - inverse(p - ey)) * (0.5 / step);
                    (0.25..=4.0).contains(&(dx.x * dy.y - dx.y * dy.x))
                })
            })
        })
    }

    fn tile_faces(&self, output: Roi, level: u8) -> Result<Vec<&FaceWarp>, LiquifyWarpError> {
        let scale = scale(level);
        let lo = V2::new(f64::from(output.x), f64::from(output.y)) * scale;
        let hi = V2::new(
            f64::from(output.x) + f64::from(output.w),
            f64::from(output.y) + f64::from(output.h),
        ) * scale;
        let faces: Vec<_> = self
            .faces
            .iter()
            .filter(|face| {
                let travel = V2::new(self.manual_bound, self.manual_bound);
                let min = face.frame.c - face.extent - travel;
                let max = face.frame.c + face.extent + travel;
                min.x < hi.x && min.y < hi.y && max.x > lo.x && max.y > lo.y
            })
            .collect();
        if faces.len() > MAX_TILE_FACES {
            return Err(LiquifyWarpError::TileFaces);
        }
        Ok(faces)
    }

    fn check_rectangles(
        &self,
        source: Roi,
        output: Roi,
        level: u8,
    ) -> Result<(), LiquifyWarpError> {
        let possible = |start: u32, size: u32, dim: u32| {
            size > 0 && f64::from(start) + f64::from(size) <= (f64::from(dim) / scale(level)).ceil()
        };
        if !possible(source.x, source.w, self.size[0])
            || !possible(source.y, source.h, self.size[1])
            || output.w == 0
            || output.h == 0
            || output.x < source.x
            || output.y < source.y
            || u64::from(output.x) + u64::from(output.w) > u64::from(source.x) + u64::from(source.w)
            || u64::from(output.y) + u64::from(output.h) > u64::from(source.y) + u64::from(source.h)
        {
            return Err(LiquifyWarpError::Input);
        }
        Ok(())
    }

    /// CPU reference for the GPU's f32 RGBA tile resampling.
    ///
    /// # Errors
    /// Returns an error for incompatible rectangles, lengths or face counts.
    pub fn warp_rgba(
        &self,
        pixels: &[[f32; 4]],
        source: Roi,
        output: Roi,
        level: u8,
        filter: WarpFilter,
    ) -> Result<Vec<[f32; 4]>, LiquifyWarpError> {
        self.resample(pixels, source, output, level, filter)
    }

    pub(crate) fn resample<const N: usize>(
        &self,
        pixels: &[[f32; N]],
        source: Roi,
        output: Roi,
        level: u8,
        filter: WarpFilter,
    ) -> Result<Vec<[f32; N]>, LiquifyWarpError> {
        self.check_rectangles(source, output, level)?;
        if pixels.len() as u64 != u64::from(source.w) * u64::from(source.h) {
            return Err(LiquifyWarpError::Input);
        }
        let faces = self.tile_faces(output, level)?;
        let at = |x: i64, y: i64| {
            let x = (x - i64::from(source.x)).clamp(0, i64::from(source.w - 1)) as usize;
            let y = (y - i64::from(source.y)).clamp(0, i64::from(source.h - 1)) as usize;
            pixels[y * source.w as usize + x]
        };
        let scale = scale(level);
        let mut result = Vec::with_capacity(output.w as usize * output.h as usize);
        for y in output.y..output.y + output.h {
            for x in output.x..output.x + output.w {
                let center = V2::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
                let p = self.inverse_l0(center * scale, &faces.iter().copied()) * scale.recip();
                let p = [p.x as f32 - 0.5, p.y as f32 - 0.5];
                #[allow(clippy::float_cmp)] // preserve pixel bits when the sample is at its center
                if p == [x as f32, y as f32] {
                    result.push(at(i64::from(x), i64::from(y)));
                } else {
                    result.push(resample(p, &at, filter));
                }
            }
        }
        Ok(result)
    }

    /// GPU warp using the same coefficients, order, tile selection and filter as the CPU reference.
    ///
    /// # Errors
    /// Returns an error for incompatible rectangles, field counts or GPU buffer limits.
    pub fn encode(
        &self,
        pass: &Warp,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::Buffer,
        tile: GpuTile<'_>,
    ) -> Result<wgpu::Buffer, LiquifyWarpError> {
        let GpuTile {
            source,
            output,
            level,
            filter,
            manual: resident,
        } = tile;
        self.check_rectangles(source, output, level)?;
        let faces = self.tile_faces(output, level)?;
        let level_scale = scale(level);
        let mut coefficients = Vec::new();
        let mut gpu_faces = Vec::with_capacity(faces.len());
        for f in faces {
            let frame = f.frame;
            let n = f64::from(f.n - 1);
            let handed = frame.x_hat.x * frame.y_hat.y - frame.x_hat.y * frame.y_hat.x;
            let uniforms = WarpUniforms {
                origin: [
                    (frame.c.x / level_scale) as f32,
                    (frame.c.y / level_scale) as f32,
                ],
                x_hat: [frame.x_hat.x as f32, frame.x_hat.y as f32],
                scale: [
                    (n * level_scale / (2.2 * frame.w)) as f32,
                    (n * level_scale / (1.8 * frame.h) * handed.signum()) as f32,
                ],
                n: u32::from(f.n),
                filter: u32::from(matches!(filter, WarpFilter::Lanczos2)),
                manual_scale: [0.0; 2],
                _pad: [0.0; 2],
            };
            let offset = u32::try_from(coefficients.len()).map_err(|_| LiquifyWarpError::Input)?;
            gpu_faces.push(WarpFace {
                uniforms: bytemuck::cast(uniforms),
                offset,
                padding: [0; 3],
            });
            coefficients.extend(
                f.spline
                    .coefficients()
                    .iter()
                    .map(|c| [(c.x / level_scale) as f32, (c.y / level_scale) as f32]),
            );
        }
        let rect = |r: Roi| [r.x, r.y, r.w, r.h];
        let (manual, manual_size) = self.manual.as_ref().map_or((&[][..], [0, 0]), |m| {
            (m.u.as_slice(), [u32::from(m.w), u32::from(m.h)])
        });
        Ok(pass.encode(
            device,
            encoder,
            input,
            &WarpInput {
                source: rect(source),
                output: rect(output),
                faces: &gpu_faces,
                coefficients: &coefficients,
                manual: resident.map_or(ManualSource::Host(manual), ManualSource::Device),
                manual_size,
                manual_long_px: (self.long_edge / level_scale) as f32,
                lanczos: matches!(filter, WarpFilter::Lanczos2),
            },
        )?)
    }
}

fn scale(level: u8) -> f64 {
    2.0_f64.powi(i32::from(level))
}

fn valid_frame(f: FaceFrame) -> bool {
    [
        f.c.x, f.c.y, f.x_hat.x, f.x_hat.y, f.y_hat.x, f.y_hat.y, f.w, f.h,
    ]
    .into_iter()
    .all(f64::is_finite)
        && f.w > 0.0
        && f.h > 0.0
        && (f.x_hat.norm() - 1.0).abs() < 1e-9
        && (f.y_hat.norm() - 1.0).abs() < 1e-9
        && (f.x_hat.x * f.y_hat.x + f.x_hat.y * f.y_hat.y).abs() < 1e-9
}

fn lanczos2(x: f32) -> f32 {
    if x.abs() < 1e-5 {
        return 1.0;
    }
    let a = std::f32::consts::PI * x;
    a.sin() * (0.5 * a).sin() / (0.5 * a * a)
}

fn resample<const N: usize>(
    p: [f32; 2],
    at: &impl Fn(i64, i64) -> [f32; N],
    filter: WarpFilter,
) -> [f32; N] {
    let [x, y] = p.map(|v| v.floor() as i64);
    let [fx, fy] = p.map(|v| v - v.floor());
    let [upper_left, upper_right, lower_left, lower_right] =
        [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
    if matches!(filter, WarpFilter::Bilinear) {
        let mix = |a, b, w| a * (1.0 - w) + b * w;
        return std::array::from_fn(|i| {
            mix(
                mix(upper_left[i], upper_right[i], fx),
                mix(lower_left[i], lower_right[i], fx),
                fy,
            )
        });
    }
    let weights = |f| [-1.0, 0.0, 1.0, 2.0].map(|i| lanczos2(f - i));
    let (wx, wy) = (weights(fx), weights(fy));
    let total = wx.iter().sum::<f32>() * wy.iter().sum::<f32>();
    let mut rgb = [0.0; N];
    for (j, j_weight) in (-1..=2).zip(wy) {
        for (i, i_weight) in (-1..=2).zip(wx) {
            let px = at(x + i, y + j);
            let w = i_weight * j_weight;
            for (dst, src) in rgb.iter_mut().zip(px) {
                *dst += src * w;
            }
        }
    }
    std::array::from_fn(|i| {
        let lo = upper_left[i]
            .min(upper_right[i])
            .min(lower_left[i].min(lower_right[i]));
        let hi = upper_left[i]
            .max(upper_right[i])
            .max(lower_left[i].max(lower_right[i]));
        (rgb[i] / total).max(lo).min(hi)
    })
}
