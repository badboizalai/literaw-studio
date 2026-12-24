//! Ảnh phân tích A01 và nguồn crop cho detector/landmark (contract `face_types.rs`).
//! `literaw-core::analysis` hiện thực [`AnalysisSource`]; crate này không phụ thuộc core.

use tokio_util::sync::CancellationToken;

use super::PointN;
use crate::runtime::AiError;

/// "Analysis space" = khung O của `GeomMap` P10: đã khử méo ống kính + áp orientation, trước
/// phối cảnh/crop (SPEC-M03 Q8). Tọa độ chuẩn hóa 0..1 theo từng cạnh, gốc trên-trái, y xuống.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalysisSpace {
    pub width_px_full: u32,
    pub height_px_full: u32,
    /// EXIF 1..8 đã áp.
    pub orientation: u8,
    pub lens_profile_hash: [u8; 32],
}

/// Ảnh phân tích A01: sRGB 8-bit, RGB xen kẽ. Không phụ thuộc `DevelopParams`.
/// Cố ý không có `Debug`: pixel ảnh người dùng không được lọt vào log (REQ-M03-11).
pub struct AnalysisImage {
    pub w: u32,
    pub h: u32,
    pub rgb8: Vec<u8>,
    pub space: AnalysisSpace,
    pub exposure_gain: f32,
    /// `literaw_core::graph::analysis_ctx_hash`.
    pub ctx_hash: [u8; 32],
}

/// `[x'; y'] = M·[x; y; 1]`; tọa độ pixel liên tục, tâm pixel i nằm ở i + ½.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine2 {
    pub m: [[f32; 3]; 2],
}

impl Affine2 {
    #[must_use]
    pub fn apply(&self, p: PointN) -> PointN {
        let [x, y] = self.m.map(|r| r[0] * p.x + r[1] * p.y + r[2]);
        PointN { x, y }
    }
}

/// Nguồn ảnh phân tích và crop độ phân giải cao từ pyramid P11.
pub trait AnalysisSource: Send + Sync {
    /// Toàn khung O, cạnh dài `min(long_edge, cạnh dài ảnh gốc)`.
    ///
    /// # Errors
    /// [`FaceError::Cancelled`]; [`FaceError::Source`] khi thiếu mức pyramid cần dùng.
    fn analysis_image(
        &self,
        long_edge: u32,
        cancel: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError>;

    /// Crop RGB8 theo affine (pixel crop → analysis chuẩn hóa), tự chọn mức pyramid (plan §2.4);
    /// cùng gain phơi sáng với ảnh phân tích, ngoài ảnh lặp pixel biên.
    ///
    /// # Errors
    /// Như [`Self::analysis_image`].
    fn sample_affine(
        &self,
        m: &Affine2,
        out_w: u32,
        out_h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError>;
}

#[derive(Debug, thiserror::Error)]
pub enum FaceError {
    /// `E_MODEL_REQUIRED` / `E_MODEL_INTEGRITY` / `E_AI_FAILED`, xem [`AiError::code`].
    #[error(transparent)]
    Ai(AiError),
    #[error("cancelled")]
    Cancelled,
    /// `E_AI_FAILED{reason: 'source'}`.
    #[error("source: {0}")]
    Source(String),
}

impl From<AiError> for FaceError {
    fn from(error: AiError) -> Self {
        match error {
            AiError::Cancelled => Self::Cancelled,
            error => Self::Ai(error),
        }
    }
}
