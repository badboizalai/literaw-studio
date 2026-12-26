//! SPEC-M03 T-M03-04 — ảnh phân tích A01 trên `PreviewPyramid` (plan §2.2, CPU tham chiếu).
//!
//! Chỉ đọc pyramid (linear Rec.2020, WB as-shot) và phần S → O của `GeomMap`: tham số sáng tạo,
//! phối cảnh và crop không ảnh hưởng kết quả (REQ-M03-02).
#![forbid(unsafe_code)]

mod exposure;
pub mod mask_refine;
pub mod parsing;
mod sample;
pub mod seg;

use std::sync::OnceLock;

use literaw_ai::face::{Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, FaceError};
use tokio_util::sync::CancellationToken;

use crate::geom::{GeomMap, Orientation};
use crate::graph::cache::ANALYSIS_LONG_EDGE;
use crate::graph::{NodeId, analysis_ctx_hash, default_registry};
use crate::pyramid::{LinearImage, PreviewPyramid};
use exposure::Encoder;
use sample::{MAX_LEVEL, Resample, level_for_step};

/// [`AnalysisSource`] trên pyramid của một session.
pub struct PyramidSource<'a> {
    pyramid: &'a PreviewPyramid,
    l0: Option<&'a LinearImage>,
    map: &'a GeomMap,
    space: AnalysisSpace,
    ctx_hash: [u8; 32],
    encoder: Encoder,
    /// Gain đo một lần trên khung `ANALYSIS_LONG_EDGE`, dùng chung cho mọi ảnh và crop.
    gain: OnceLock<f32>,
}

impl<'a> PyramidSource<'a> {
    /// Pyramid không giữ L0 (REQ-P11-01), nên ảnh có cạnh dài mức L1 < 2048 px phải kèm `l0`.
    ///
    /// # Errors
    /// [`FaceError::Source`] khi pyramid, `l0` và `map` không cùng kích thước ảnh nguồn.
    pub fn new(
        pyramid: &'a PreviewPyramid,
        l0: Option<&'a LinearImage>,
        map: &'a GeomMap,
        source_fast_hash: &str,
        lens_profile_hash: [u8; 32],
    ) -> Result<Self, FaceError> {
        let (w, h) = map.src_size;
        let l0_ok = l0.is_none_or(|i| {
            (i.w, i.h) == map.src_size && i.data.len() == i.w as usize * i.h as usize
        });
        if w == 0 || h == 0 || pyramid.dims(0) != map.src_size || !l0_ok {
            return Err(FaceError::Source("source size mismatch".into()));
        }
        let a01 = default_registry()
            .get(NodeId("A01"))
            .ok_or_else(|| FaceError::Source("node A01 not registered".into()))?;
        let orientation = (1..=8)
            .find(|&o| Orientation::from_exif(o) == map.orient)
            .ok_or_else(|| FaceError::Source("invalid orientation".into()))?;
        let (width_px_full, height_px_full) = if map.orient.swaps_axes() {
            (h, w)
        } else {
            (w, h)
        };
        Ok(Self {
            pyramid,
            l0,
            map,
            space: AnalysisSpace {
                width_px_full,
                height_px_full,
                orientation,
                lens_profile_hash,
            },
            ctx_hash: analysis_ctx_hash(a01, source_fast_hash, orientation, &lens_profile_hash),
            encoder: Encoder::new().map_err(|e| FaceError::Source(e.to_string()))?,
            gain: OnceLock::new(),
        })
    }

    fn o_size(&self) -> [f64; 2] {
        [self.space.width_px_full, self.space.height_px_full].map(f64::from)
    }

    /// Kích thước khung O thu về `long_edge` và mức nhỏ nhất đủ cạnh dài.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // ≤ cạnh ảnh gốc (u32)
    fn frame(&self, long_edge: u32) -> (u32, u32, u8) {
        let [w, h] = self.o_size();
        let long = long_edge.clamp(1, w.max(h) as u32);
        let k = f64::from(long) / w.max(h);
        let level = (0..=MAX_LEVEL).rev().find(|&l| {
            let (lw, lh) = self.pyramid.dims(l);
            lw.max(lh) >= long
        });
        let px = |n: f64| ((n * k).round() as u32).max(1);
        (px(w), px(h), level.unwrap_or(0))
    }

    fn resample(&self, m: [[f64; 3]; 2], level: u8) -> Result<Resample<'_>, FaceError> {
        let img = if level == 0 {
            self.l0
        } else {
            self.pyramid.level(level)
        };
        let img =
            img.ok_or_else(|| FaceError::Source(format!("pyramid level {level} not resident")))?;
        Ok(Resample::new(img, level, self.map, self.o_size(), m))
    }

    /// `0,18 / median(Y)` trên vùng giữa 60% của khung 2048 (plan §2.2 bước 2).
    fn gain(&self, cancel: &CancellationToken) -> Result<f32, FaceError> {
        if let Some(&g) = self.gain.get() {
            return Ok(g);
        }
        let (w, h, level) = self.frame(ANALYSIS_LONG_EDGE);
        let (x0, y0) = (w / 5, h / 5);
        let (fw, fh) = (f64::from(w), f64::from(h));
        let centre = [
            [1.0 / fw, 0.0, f64::from(x0) / fw],
            [0.0, 1.0 / fh, f64::from(y0) / fh],
        ];
        let luma = self.resample(centre, level)?.run(
            (w - 2 * x0, h - 2 * y0),
            cancel,
            exposure::luminance,
        )?;
        Ok(*self.gain.get_or_init(|| exposure::auto_gain(luma)))
    }
}

impl AnalysisSource for PyramidSource<'_> {
    fn analysis_image(
        &self,
        long_edge: u32,
        cancel: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError> {
        let gain = self.gain(cancel)?;
        let (w, h, level) = self.frame(long_edge);
        let full = [
            [1.0 / f64::from(w), 0.0, 0.0],
            [0.0, 1.0 / f64::from(h), 0.0],
        ];
        let px = self
            .resample(full, level)?
            .run((w, h), cancel, |rgb| self.encoder.srgb8(rgb, gain))?;
        Ok(AnalysisImage {
            w,
            h,
            rgb8: px.into_flattened(),
            space: self.space,
            exposure_gain: gain,
            ctx_hash: self.ctx_hash,
        })
    }

    fn sample_affine(
        &self,
        m: &Affine2,
        out_w: u32,
        out_h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        let gain = self.gain(cancel)?;
        let m = m.m.map(|r| r.map(f64::from));
        // Không có L0 ⇒ L1 là mức mịn nhất (mặt nhỏ bị phóng to thay vì lỗi).
        let finest = u8::from(self.l0.is_none());
        let level = level_for_step(sample::step_px(&m, self.o_size()), finest);
        let px = self
            .resample(m, level)?
            .run((out_w, out_h), cancel, |rgb| self.encoder.srgb8(rgb, gain))?;
        Ok(px.into_flattened())
    }
}
