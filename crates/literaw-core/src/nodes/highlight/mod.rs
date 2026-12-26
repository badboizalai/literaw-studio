//! SPEC-P05 T-P05-07 — giai đoạn H (highlight reconstruction) cuối N04, hiện thực hook của P03.
pub mod clip;

use super::demosaic::HighlightStage;
use super::demosaic::normalize::NormMosaic;
use crate::params::HlReconstruct;

/// `HighlightStage` của SPEC-P05.
pub struct HighlightRecon;

impl HighlightStage for HighlightRecon {
    fn impl_version(&self) -> u32 {
        1
    }

    // Mặt nạ clip đọc khối 3×3, nằm trong halo của mọi thuật toán demosaic.
    fn halo(&self, _: HlReconstruct) -> u32 {
        0
    }

    fn apply(&self, mode: HlReconstruct, mosaic: &NormMosaic<'_>, rgb: &mut [[f32; 3]]) {
        match mode {
            HlReconstruct::Clip => clip::apply(mosaic, rgb),
            // shortcut: `opposed` chưa đổi pixel; T-P05-08 hiện thực và tăng `impl_version`.
            HlReconstruct::Off | HlReconstruct::Opposed => {}
        }
    }
}
