//! SPEC-U08 reference matching on the CPU. Retain one target proxy and scalar reference stats.

use std::sync::OnceLock;

use literaw_color::primaries::{mat_inv, mat_vec};
use literaw_core::nodes::color_base::{ColorBaseParamsGpu, ColorBaseSource, color_base_px};
use literaw_core::nodes::demosaic::halfsize::{HalfSizeError, halfsize_cpu};
use literaw_core::nodes::demosaic::normalize::{
    NormMosaic, NormalizeError, RawMosaic, normalize_cpu,
};
use literaw_core::nodes::demosaic::{pad::Cfa, tile::Roi};
use literaw_core::nodes::tone::Y_REC2020;
use literaw_core::nodes::wb::{AWB_CONSTS_V1, WbResolved, temp_tint_from_multipliers};
use literaw_core::params::{DevelopParams, SourceKind, Wb, WbMode, param_catalog};
use literaw_core::stats::awb::auto_wb;
use literaw_raw::RawImage;
use serde_json::json;

use super::{CopyGroup, ImageId, SettingsClipboard, SkipReason};

const MAX_PROXY_PIXELS: u32 = 500_000;
const MAX_DELTA_EV: f64 = 3.0;
const LAB_EPSILON: f64 = 216.0 / 24_389.0;
const LAB_KAPPA: f64 = 24_389.0 / 27.0;
const EV: usize = 0;
const TEMP: usize = 1;
const TINT: usize = 2;

#[derive(Debug, thiserror::Error)]
pub enum MatchProxyError {
    #[error(transparent)]
    Normalize(#[from] NormalizeError),
    #[error(transparent)]
    HalfSize(#[from] HalfSizeError),
    #[error("RAW has no half-size pixels")]
    Empty,
}

pub struct MatchProxy {
    source: ColorBaseSource,
    width: u32,
    height: u32,
    /// Camera-native RGB with an invariant pre-WB clipping flag (P05 L3 convention).
    pixels: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, Copy)]
pub struct ReferenceStats {
    pub mean_lstar: f64,
    /// Rendered neutral chromaticity in linear Rec.2020 at 18% Y.
    pub rendered_neutral: [f32; 3],
}

#[derive(Debug)]
pub struct MatchValues {
    pub ev: Option<f32>,
    pub wb: Option<Wb>,
}

impl MatchValues {
    /// Limit the existing sync/History path to the four leaves owned by matching.
    #[must_use]
    pub fn clipboard(self, source_image: ImageId) -> SettingsClipboard {
        let mut groups = Vec::new();
        let mut values = serde_json::Map::new();
        if let Some(ev) = self.ev {
            groups.push(CopyGroup::Tone);
            values.insert("/exposure/ev".into(), json!(ev));
        }
        if let Some(wb) = self.wb {
            groups.push(CopyGroup::Wb);
            values.insert("/wb/mode".into(), json!(wb.mode));
            values.insert("/wb/temp_k".into(), json!(wb.temp_k));
            values.insert("/wb/tint".into(), json!(wb.tint));
        }
        SettingsClipboard {
            source_image,
            groups,
            values,
        }
    }
}

impl MatchProxy {
    /// Build a half-size camera-native proxy from one decoded RAW and its resolved color source.
    ///
    /// # Errors
    /// The RAW mosaic cannot be normalized or demosaiced, or yields no pixels.
    pub fn from_raw(raw: &RawImage, source: ColorBaseSource) -> Result<Self, MatchProxyError> {
        let cfa = match raw.cfa {
            literaw_raw::Cfa::Bayer(pattern) => Cfa::Bayer(pattern),
            literaw_raw::Cfa::XTrans(pattern) => Cfa::XTrans(pattern),
            literaw_raw::Cfa::None => Cfa::None,
        };
        let mosaic = RawMosaic {
            mosaic: &raw.mosaic,
            width: raw.width,
            height: raw.height,
            cfa: &cfa,
            black_per_cfa: &raw.color.black_per_cfa,
            white: raw.color.white,
            wb_ref: [1.0; 3],
        };
        let reduced = sample_bayer_blocks(&mosaic);
        let mosaic = reduced
            .as_ref()
            .map_or(mosaic, |(data, width, height)| RawMosaic {
                mosaic: data,
                width: *width,
                height: *height,
                ..mosaic
            });
        let norm = normalize_cpu(
            &mosaic,
            Roi {
                x: 0,
                y: 0,
                w: mosaic.width,
                h: mosaic.height,
            },
        )?;
        let half = halfsize_cpu(&NormMosaic {
            data: &norm,
            width: mosaic.width,
            height: mosaic.height,
            cfa: &cfa,
            wb_ref: [1.0; 3],
        })?;
        if half.width == 0 || half.height == 0 {
            return Err(MatchProxyError::Empty);
        }
        let (width, height, stride) = proxy_grid(half.width, half.height);
        // Sample at the center of each proxy cell so clipping is evaluated on sensor data.
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let sy = cell_center(y, stride, half.height);
                let sx = cell_center(x, stride, half.width);
                let [r, g, b] = half.rgb[(sy * half.width + sx) as usize];
                let clipped = [r, g, b].iter().any(|&c| c >= 0.98 || c <= 0.002);
                pixels.push([r, g, b, f32::from(u8::from(clipped))]);
            }
        }
        Ok(Self {
            source,
            width,
            height,
            pixels,
        })
    }

    /// Measure the current reference. Validate it before planning any target.
    ///
    /// # Errors
    /// Returns `Clipped` or `NoNeutral` when the reference cannot be matched.
    pub fn reference(&self, params: &DevelopParams) -> Result<ReferenceStats, SkipReason> {
        let auto = self.neutral()?;
        let uniforms = self.uniforms(params, auto)?;
        let neutral = color_base_px(auto.mul.map(f32::recip), &uniforms);
        let y = luminance(neutral);
        if y <= 0.0 || !y.is_finite() {
            return Err(SkipReason::NoNeutral);
        }
        Ok(ReferenceStats {
            mean_lstar: self.lightness(&uniforms).at(0.0),
            rendered_neutral: neutral.map(|c| c * (0.18 / y)),
        })
    }

    fn neutral(&self) -> Result<WbResolved, SkipReason> {
        let clipped = self.pixels.iter().filter(|p| p[3] != 0.0).count();
        if clipped * 5 > self.pixels.len() * 2 {
            return Err(SkipReason::Clipped);
        }
        let auto = auto_wb(
            &self.pixels,
            self.source.wb_as_shot.unwrap_or_default(),
            &self.source.model,
            &AWB_CONSTS_V1,
        );
        // P05's render fallback clamps an out-of-range estimate. A saturated estimate
        // at a slider limit is insufficient evidence of a neutral for batch matching.
        let (t_min, t_max, _) = slider(TEMP)?;
        let (g_min, g_max, _) = slider(TINT)?;
        if auto.temp_k <= t_min || auto.temp_k >= t_max || auto.tint <= g_min || auto.tint >= g_max
        {
            return Err(SkipReason::NoNeutral);
        }
        Ok(auto)
    }

    fn uniforms(
        &self,
        params: &DevelopParams,
        auto: WbResolved,
    ) -> Result<ColorBaseParamsGpu, SkipReason> {
        let mut source = self.source.clone();
        if params.wb.mode == WbMode::Auto {
            source.wb_as_shot = Some(auto.mul);
        }
        source.resolve(params).map_err(|_| SkipReason::NoNeutral)
    }

    fn lightness(&self, uniforms: &ColorBaseParamsGpu) -> Lightness {
        let sigma = 0.35 * f64::from(self.width.min(self.height));
        let weights = |len: u32| -> Vec<f64> {
            let center = f64::from(len - 1) * 0.5;
            (0..len)
                .map(|i| (-0.5 * ((f64::from(i) - center) / sigma).powi(2)).exp())
                .collect()
        };
        let (wx, wy) = (weights(self.width), weights(self.height));
        let mut sorted = Vec::with_capacity(self.pixels.len());
        for (row, wy) in self.pixels.chunks_exact(self.width as usize).zip(wy) {
            for (&[r, g, b, clipped], &wx) in row.iter().zip(&wx) {
                if clipped == 0.0 {
                    let y = luminance(color_base_px([r, g, b], uniforms)).max(0.0);
                    sorted.push((y, wx * wy));
                }
            }
        }
        sorted.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let trim = sorted.len() / 20;
        let mut sum = [0.0; 3];
        let rows = sorted[trim..sorted.len() - trim]
            .iter()
            .map(|&(y, w)| {
                let y = f64::from(y);
                sum[0] += w;
                sum[1] += w * y;
                sum[2] += w * y.cbrt();
                (y, sum)
            })
            .collect();
        Lightness { rows, total: sum }
    }
}

fn proxy_grid(width: u32, height: u32) -> (u32, u32, u32) {
    let mut stride = 1;
    while width.div_ceil(stride) * height.div_ceil(stride) > MAX_PROXY_PIXELS {
        stride += 1;
    }
    (width.div_ceil(stride), height.div_ceil(stride), stride)
}

fn cell_center(cell: u32, stride: u32, extent: u32) -> u32 {
    (cell * stride + stride / 2).min(extent - 1)
}

/// Each Bayer half-size pixel depends on its own 2×2 sensor block. Gather the
/// blocks the proxy will keep first, preserving CFA and black-level phase.
fn sample_bayer_blocks(raw: &RawMosaic<'_>) -> Option<(Vec<u16>, u32, u32)> {
    let (full_w, full_h) = (raw.width / 2, raw.height / 2);
    let (width, height, stride) = proxy_grid(full_w, full_h);
    let raw_width = raw.width as usize;
    if !matches!(raw.cfa, Cfa::Bayer(_))
        || stride == 1
        || raw.mosaic.len() < raw_width * raw.height as usize
    {
        return None;
    }
    let mut sampled = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let first_row = 2 * cell_center(y, stride, full_h) as usize;
        for row in first_row..first_row + 2 {
            for x in 0..width {
                let offset = row * raw_width + 2 * cell_center(x, stride, full_w) as usize;
                sampled.extend_from_slice(&raw.mosaic[offset..offset + 2]);
            }
        }
    }
    Some((sampled, 2 * width, 2 * height))
}

fn luminance([r, g, b]: [f32; 3]) -> f32 {
    r * Y_REC2020[0] + g * Y_REC2020[1] + b * Y_REC2020[2]
}

struct Lightness {
    rows: Vec<(f64, [f64; 3])>,
    total: [f64; 3],
}

impl Lightness {
    fn at(&self, delta_ev: f64) -> f64 {
        // Positive gains preserve trim order. Below the Lab knee sum Y; above it
        // sum cubic roots. Prefix sums avoid rerendering/scanning for each probe.
        let gain = delta_ev.exp2();
        let split = self.rows.partition_point(|&(y, _)| y <= LAB_EPSILON / gain);
        let [w0, y0, root0] = split.checked_sub(1).map_or([0.0; 3], |i| self.rows[i].1);
        let [w, _, root] = self.total;
        (LAB_KAPPA * gain * y0 + 116.0 * gain.cbrt() * (root - root0) - 16.0 * (w - w0)) / w
    }
}

type Slider = (f64, f64, f64);

fn slider(index: usize) -> Result<Slider, SkipReason> {
    static SLIDERS: OnceLock<[Option<Slider>; 3]> = OnceLock::new();
    let sliders = SLIDERS.get_or_init(|| {
        let catalog = param_catalog(SourceKind::Raw);
        ["/exposure/ev", "/wb/temp_k", "/wb/tint"].map(|path| {
            let meta = catalog.iter().find(|m| m.path == path)?;
            Some((meta.min?, meta.max?, meta.step?))
        })
    });
    sliders[index].ok_or(SkipReason::Extreme)
}

fn rounded(value: f64, index: usize) -> Result<f64, SkipReason> {
    let (min, max, step) = slider(index)?;
    if !(min..=max).contains(&value) {
        return Err(SkipReason::Extreme);
    }
    let value = (value / step).round() * step;
    Ok(value + 0.0) // Canonicalize negative zero.
}

/// Solve WB first, then EV, against the validated reference. The caller validates that
/// at least one adjustment is selected and can apply the result through batch sync.
///
/// # Errors
/// Returns the target skip reason when no solution lies within U08 and P02 bounds.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn match_plan(
    reference: &ReferenceStats,
    target: &MatchProxy,
    params: &DevelopParams,
    exposure: bool,
    wb: bool,
) -> Result<MatchValues, SkipReason> {
    let auto = target.neutral()?;
    let mut next = params.clone();
    if wb {
        // Project the desired working-space neutral back into the target's balanced
        // camera space at its P05 auto white. Combine that correction with auto WB.
        let model = &target.source.model;
        let white = literaw_color::cct::xy_from_cct_duv(
            auto.temp_k,
            auto.tint * literaw_core::nodes::wb::TINT_TO_DUV,
        );
        let cam_to_work = model
            .cam_to_work(white)
            .map_err(|_| SkipReason::NoNeutral)?;
        let work_to_cam = mat_inv(&cam_to_work).map_err(|_| SkipReason::NoNeutral)?;
        let correction = mat_vec(&work_to_cam, reference.rendered_neutral.map(f64::from));
        let mul = std::array::from_fn(|i| (f64::from(auto.mul[i]) * correction[i]) as f32);
        if !mul.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err(SkipReason::NoNeutral);
        }
        let (temp, tint, converged) = temp_tint_from_multipliers(model, mul);
        if !converged {
            return Err(SkipReason::NoNeutral);
        }
        next.wb = Wb {
            mode: WbMode::Custom,
            temp_k: rounded(temp, TEMP)? as u16,
            tint: rounded(tint, TINT)? as i16,
        };
    }
    let ev = if exposure {
        let l = target.lightness(&target.uniforms(&next, auto)?);
        let current = f64::from(params.exposure.ev);
        let (min, max, _) = slider(EV)?;
        let mut lo = (-MAX_DELTA_EV).max(min - current);
        let mut hi = MAX_DELTA_EV.min(max - current);
        if !(l.at(lo)..=l.at(hi)).contains(&reference.mean_lstar) {
            return Err(SkipReason::Extreme);
        }
        for _ in 0..24 {
            let mid = f64::midpoint(lo, hi);
            if l.at(mid) < reference.mean_lstar {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(rounded(current + f64::midpoint(lo, hi), EV)? as f32)
    } else {
        None
    };
    Ok(MatchValues {
        ev,
        wb: wb.then_some(next.wb),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-PERF-BAT-006: sampling before normalization keeps the same Bayer phase and edge pixels.
    #[test]
    fn early_bayer_sampling_preserves_sensor_blocks() {
        let (width, height) = (2049, 1001);
        let data: Vec<_> = (0..=u16::MAX)
            .cycle()
            .take((width * height) as usize)
            .collect();
        let raw = RawMosaic {
            mosaic: &data,
            width,
            height,
            cfa: &Cfa::Bayer([[0, 1], [1, 2]]),
            black_per_cfa: &[20.0, 40.0, 60.0, 80.0],
            white: 65535.0,
            wb_ref: [1.0; 3],
        };
        let Some((sampled, sw, sh)) = sample_bayer_blocks(&raw) else {
            panic!("512,000 half-size pixels require downsampling");
        };
        assert_eq!((sw, sh), (1024, 500));
        let sensor_width = width as usize;
        assert_eq!(
            &sampled[..2],
            &data[2 * sensor_width + 2..2 * sensor_width + 4]
        );
        assert_eq!(
            &sampled[1024..1026],
            &data[3 * sensor_width + 2..3 * sensor_width + 4]
        );
        assert_eq!(
            &sampled[sampled.len() - 2..],
            &data[999 * sensor_width + 2046..999 * sensor_width + 2048],
        );
    }
}
