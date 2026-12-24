//! `lens.*` + EXIF + DB → hệ số của một khung cho N02/N17 (REQ-P10-02/03).

use literaw_raw::meta::ImageMeta;

use super::db::LensDb;
use super::interp::{interp_distortion, interp_tca, interp_vignette, s_auto};
use super::matcher::CROP_TOLERANCE;
use super::models::radius_norm;
use super::{ExifLensQuery, LensMatch, LensResolved, TcaModel};
use crate::params::Lens;

impl From<&ImageMeta> for ExifLensQuery {
    fn from(meta: &ImageMeta) -> Self {
        Self {
            cam_maker: meta.make.clone(),
            cam_model: meta.model.clone(),
            lens_model: meta.lens.as_ref().and_then(|l| l.model.clone()),
            focal_mm: meta.exposure.focal_mm.map(f64::from),
            focal35_mm: meta.exposure.focal_35mm.map(f64::from),
            aperture: meta.exposure.f_number.map(f64::from),
            distance_m: None,
        }
    }
}

/// Lens của một ảnh: khớp DB một lần khi mở ảnh, hệ số tính lại mỗi khung.
pub struct ImageLens<'a> {
    db: &'a LensDb,
    exif: ExifLensQuery,
    crop_factor: Option<f64>,
    auto: Option<LensMatch>,
}

impl<'a> ImageLens<'a> {
    #[must_use]
    pub fn new(db: &'a LensDb, exif: ExifLensQuery) -> Self {
        Self {
            crop_factor: db.crop_factor(&exif),
            auto: db.find(&exif),
            db,
            exif,
        }
    }

    /// Hệ số cho khung S cỡ `size` px. `None` ("không có profile") khi lens tắt, `profile_id = none`,
    /// không khớp, hoặc thiếu tiêu cự / crop factor để đặt đúng bán kính.
    #[must_use]
    pub fn resolve(&self, lens: &Lens, size: (u32, u32)) -> Option<LensResolved> {
        if !lens.enable {
            return None;
        }
        let id = match lens.profile_id.as_str() {
            "none" => return None,
            "auto" => &self.auto.as_ref()?.profile_id,
            id => id,
        };
        let crop = self.crop_factor?;
        // cùng id có thể được hiệu chuẩn trên nhiều crop: lấy bản sát máy nhất
        let profile = self
            .db
            .profiles()
            .iter()
            .filter(|p| p.id == id && crop >= CROP_TOLERANCE * p.crop_factor)
            .max_by(|a, b| a.crop_factor.total_cmp(&b.crop_factor))?;
        let (lo, hi) = profile.focal_range;
        let focal = self.exif.focal_mm.or((lo >= hi).then_some(lo))?;

        let (w, h) = (f64::from(size.0), f64::from(size.1));
        let (r_norm_px, r_norm_vig_px) =
            radius_norm(w, h, crop, profile.crop_factor, profile.calib_aspect);
        let distortion = interp_distortion(&profile.distortion, focal);
        let s_dist = f64::from(lens.distortion) / 100.0;
        Some(LensResolved {
            s_auto: s_auto(&distortion, s_dist, w, h, r_norm_px),
            distortion,
            tca: if lens.ca {
                interp_tca(&profile.tca, focal)
            } else {
                TcaModel::None
            },
            vignette: self
                .exif
                .aperture
                .and_then(|n| interp_vignette(&profile.vignetting, focal, n, self.exif.distance_m)),
            r_norm_px,
            r_norm_vig_px,
            s_dist,
            v_vig: f64::from(lens.vignette) / 100.0,
        })
    }
}
