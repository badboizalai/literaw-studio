//! REQ-M06-04 — alpha-blended clone in the input's linear RGB space.

use super::{HealError, RoiAlpha, RoiImage};

/// Return a copy of the ROI with the provided alpha-blended source offset.
///
/// Fractional offsets use bilinear sampling. Every sample reads the original
/// ROI, including when source and target overlap.
///
/// # Errors
/// Returns an error for invalid buffers, alpha or source coordinates, or if
/// allocating the output fails.
pub fn clone(img: &RoiImage, alpha: &RoiAlpha, offset_px: [f32; 2]) -> Result<RoiImage, HealError> {
    let source = Source::new(img, alpha, offset_px)?;
    let mut out = copy_roi(img)?;
    let width = img.w as usize;
    for y in 0..img.h {
        for x in 0..img.w {
            let i = y as usize * width + x as usize;
            let a = alpha.a[i];
            if a <= 0.0 {
                continue;
            }
            source.check_center(x, y)?;
            let src = source.sample(f64::from(x), f64::from(y));
            let a = f64::from(a);
            for (dst, src) in out.px[3 * i..][..3].iter_mut().zip(src) {
                #[allow(clippy::cast_possible_truncation)]
                {
                    *dst = ((1.0 - a) * f64::from(*dst) + a * src) as f32;
                }
            }
        }
    }
    Ok(out)
}

pub(super) fn invalid(path: &str, reason: &str) -> HealError {
    HealError::InvalidArg {
        path: path.into(),
        reason: reason.into(),
        max: None,
    }
}

pub(super) fn copy_roi(img: &RoiImage) -> Result<RoiImage, HealError> {
    let mut px = Vec::new();
    px.try_reserve_exact(img.px.len())
        .map_err(|_| HealError::Oom)?;
    px.extend_from_slice(&img.px);
    Ok(RoiImage {
        w: img.w,
        h: img.h,
        px,
    })
}

pub(super) struct Source<'a> {
    img: &'a RoiImage,
    offset: [f64; 2],
}

impl<'a> Source<'a> {
    pub(super) fn new(
        img: &'a RoiImage,
        alpha: &RoiAlpha,
        offset_px: [f32; 2],
    ) -> Result<Self, HealError> {
        let pixels = (img.w as usize).checked_mul(img.h as usize);
        if img.w == 0
            || img.h == 0
            || pixels.and_then(|n| n.checked_mul(3)) != Some(img.px.len())
            || img.px.iter().any(|p| !p.is_finite())
        {
            return Err(invalid("image", "invalid_roi"));
        }
        if (img.w, img.h) != (alpha.w, alpha.h)
            || pixels != Some(alpha.a.len())
            || alpha.a.iter().any(|a| !(0.0..=1.0).contains(a))
        {
            return Err(invalid("alpha", "invalid_roi_alpha"));
        }
        if offset_px.iter().any(|p| !p.is_finite()) {
            return Err(invalid("offset_px", "non_finite"));
        }
        Ok(Self {
            img,
            offset: offset_px.map(f64::from),
        })
    }

    pub(super) fn check_center(&self, x: u32, y: u32) -> Result<(), HealError> {
        if !(0.0..=f64::from(self.img.w - 1)).contains(&(f64::from(x) + self.offset[0]))
            || !(0.0..=f64::from(self.img.h - 1)).contains(&(f64::from(y) + self.offset[1]))
        {
            return Err(invalid("offset_px", "source_outside_image"));
        }
        Ok(())
    }

    /// Extend guide samples at the image edge for Poisson's one-pixel stencil.
    /// Source centers must separately pass check_center.
    pub(super) fn sample(&self, x: f64, y: f64) -> [f64; 3] {
        let last_x = self.img.w - 1;
        let last_y = self.img.h - 1;
        let sx = (x + self.offset[0]).clamp(0.0, f64::from(last_x));
        let sy = (y + self.offset[1]).clamp(0.0, f64::from(last_y));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (x0, y0) = (sx as u32, sy as u32);
        let (x1, y1) = ((x0 + 1).min(last_x), (y0 + 1).min(last_y));
        bilinear(
            self.pixel(x0 as usize, y0 as usize),
            self.pixel(x1 as usize, y0 as usize),
            self.pixel(x0 as usize, y1 as usize),
            self.pixel(x1 as usize, y1 as usize),
            [sx - f64::from(x0), sy - f64::from(y0)],
        )
    }

    pub(super) fn difference(&self, x: u32, y: u32, dx: i32, dy: i32) -> [f64; 3] {
        let tx = x.saturating_add_signed(dx).min(self.img.w - 1) as usize;
        let ty = y.saturating_add_signed(dy).min(self.img.h - 1) as usize;
        let target = self.pixel(tx, ty);
        let source = self.sample(f64::from(x) + f64::from(dx), f64::from(y) + f64::from(dy));
        std::array::from_fn(|c| source[c] - target[c])
    }

    fn pixel(&self, x: usize, y: usize) -> [f64; 3] {
        let i = 3 * (y * self.img.w as usize + x);
        std::array::from_fn(|c| f64::from(self.img.px[i + c]))
    }
}

pub(super) fn bilinear(
    tl: [f64; 3],
    tr: [f64; 3],
    bl: [f64; 3],
    br: [f64; 3],
    [tx, ty]: [f64; 2],
) -> [f64; 3] {
    std::array::from_fn(|c| {
        let top = (1.0 - tx) * tl[c] + tx * tr[c];
        let bottom = (1.0 - tx) * bl[c] + tx * br[c];
        (1.0 - ty) * top + ty * bottom
    })
}
