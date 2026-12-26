//! SPEC-M01 T-M01-06 — trọng số màu và biên trên guide trung tính (REQ-M01-09).

use super::coord::{CoordMap, RenderRegion};
use super::stroke::GuideSource;
use crate::nodes::tone::smoothstep;
use crate::params::mask::{MaskError, UvO};

const REF_LEVEL: u8 = 2;
const SIGMA_C: f32 = 0.04;

pub(super) struct AutoMask<'a> {
    guide: &'a dyn GuideSource,
    map: &'a dyn CoordMap,
    source_size: [u32; 2],
}

impl<'a> AutoMask<'a> {
    pub(super) fn new(
        guide: &'a dyn GuideSource,
        map: &'a dyn CoordMap,
    ) -> Result<Self, MaskError> {
        let source_size = map
            .s_pixel_size()
            .filter(|size| !size.contains(&0))
            .ok_or_else(|| guide_error("missing source frame for auto mask"))?;
        Ok(Self {
            guide,
            map,
            source_size,
        })
    }

    /// Song tuyến tại tâm dab trong khung S L2. Tâm nằm ngoài ảnh không có màu tham chiếu.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // chỉ số kẹp trong ảnh, phần lẻ chuyển sang f32 để nội suy
    pub(super) fn reference(&self, uv: UvO) -> Result<Option<[f32; 3]>, MaskError> {
        let Some(px) = self.map.o_to_s_l0(uv) else {
            return Ok(None);
        };
        let step = 1 << REF_LEVEL;
        let [w, h] = self.source_size.map(|n| n.div_ceil(step));
        let axis = |p: f64, n: u32| {
            let v = (p / f64::from(step) - 0.5).clamp(0.0, f64::from(n - 1));
            let i = v as u32;
            (i, 2.min(n - i), v.fract() as f32)
        };
        let (x, w, tx) = axis(px[0], w);
        let (y, h, ty) = axis(px[1], h);
        let patch = self.read(RenderRegion {
            level: REF_LEVEL,
            x,
            y,
            w,
            h,
        })?;
        let top_right = (w - 1) as usize;
        let bottom_left = ((h - 1) * w) as usize;
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        Ok(Some(std::array::from_fn(|i| {
            let top = lerp(patch[0][i], patch[top_right][i], tx);
            let bottom = lerp(patch[bottom_left][i], patch[bottom_left + top_right][i], tx);
            lerp(top, bottom, ty)
        })))
    }

    /// Sai phân trung tâm tại level render, một phía ở mép ảnh. Halo 1 px giữ kết quả qua biên ô.
    #[allow(clippy::cast_precision_loss)] // mẫu số là 1 hoặc 2
    pub(super) fn pixels(&self, tile: RenderRegion) -> Result<Vec<GuidePixel>, MaskError> {
        let step = 1 << tile.level.min(31);
        let [w, h] = self.source_size.map(|n| n.div_ceil(step));
        if tile.w > w.saturating_sub(tile.x) || tile.h > h.saturating_sub(tile.y) {
            return Err(guide_error("auto mask region outside source frame"));
        }
        let x = tile.x.saturating_sub(1);
        let y = tile.y.saturating_sub(1);
        let right = tile.x + tile.w;
        let bottom = tile.y + tile.h;
        let padded = RenderRegion {
            x,
            y,
            w: right.saturating_add(1).min(w) - x,
            h: bottom.saturating_add(1).min(h) - y,
            ..tile
        };
        let patch = self.read(padded)?;
        let at = |x: u32, y: u32| {
            patch[(y - padded.y) as usize * padded.w as usize + (x - padded.x) as usize]
        };
        Ok((tile.y..bottom)
            .flat_map(|y| {
                (tile.x..right).map(move |x| {
                    let left = x.saturating_sub(1);
                    let right = (x + 1).min(w - 1);
                    let top = y.saturating_sub(1);
                    let bottom = (y + 1).min(h - 1);
                    let dx = (at(right, y)[0] - at(left, y)[0]) / (right - left).max(1) as f32;
                    let dy = (at(x, bottom)[0] - at(x, top)[0]) / (bottom - top).max(1) as f32;
                    GuidePixel {
                        color: at(x, y),
                        gradient: dx.hypot(dy),
                    }
                })
            })
            .collect())
    }

    fn read(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        let patch = self.guide.oklab(region)?;
        if patch.len() != region.w as usize * region.h as usize
            || patch.iter().flatten().any(|value| !value.is_finite())
        {
            return Err(guide_error("invalid auto mask guide pixels"));
        }
        Ok(patch)
    }
}

pub(super) struct GuidePixel {
    color: [f32; 3],
    gradient: f32,
}

impl GuidePixel {
    pub(super) fn weight(&self, reference: [f32; 3], radius_px: f32) -> f32 {
        let distance2: f32 = self
            .color
            .iter()
            .zip(reference)
            .map(|(a, b)| (a - b).powi(2))
            .sum();
        let color_weight = (-distance2 / (2.0 * SIGMA_C * SIGMA_C)).exp();
        let edge_weight = 1.0 - smoothstep(0.08, 0.20, self.gradient * radius_px);
        color_weight * edge_weight
    }
}

fn guide_error(reason: &str) -> MaskError {
    MaskError::InvalidArg {
        path: "guide".into(),
        reason: reason.into(),
        max: None,
    }
}
