//! SPEC-M01 T-M01-04 — lưới render (khung S) → khung O chuẩn hóa của mask (REQ-M01-02).

use crate::geom::GeomMap;
use crate::params::mask::UvO;

/// Vùng render: level pyramid (P11) + ROI pixel ở lưới khung S của level đó.
#[derive(Debug, Clone, Copy)]
pub struct RenderRegion {
    pub level: u8,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Ánh xạ S(level) → O chuẩn hóa (bọc `GeomMap` P10, REQ-P10-15).
pub trait CoordMap: Send + Sync {
    /// `px` liên tục ở `level`: tâm pixel `i` nằm tại `i + ½`, tức `(i + ½)·2^level` px L0.
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> UvO;
    /// `[W_O, H_O]` ở L0.
    fn o_pixel_size(&self) -> [u32; 2];

    /// Kích thước khung S ở L0, cần khi lấy mẫu guide Auto Mask.
    fn s_pixel_size(&self) -> Option<[u32; 2]> {
        None
    }

    /// O chuẩn hóa → S ở L0 để lấy màu tại tâm dab. `None` nếu điểm nằm ngoài ảnh.
    fn o_to_s_l0(&self, _uv: UvO) -> Option<[f64; 2]> {
        None
    }
}

impl CoordMap for GeomMap {
    /// Điểm ngoài ảnh (halo, pixel cuối của level cạnh lẻ) kẹp về mép. Vùng gập của profile méo
    /// không có nghịch đảo và không điểm đầu ra nào đọc tới: bỏ qua méo để toạ độ vẫn hữu hạn.
    #[allow(clippy::cast_possible_truncation)] // `UvO` của hợp đồng là f32
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> UvO {
        let size = [f64::from(self.src_size.0), f64::from(self.src_size.1)];
        let k = 2f64.powi(level.into());
        let s = [0, 1].map(|i| (f64::from(px[i]) * k).clamp(0.0, size[i]));
        self.source_to_oriented(s)
            .unwrap_or_else(|| {
                let d = [s[0] / size[0] - 0.5, s[1] / size[1] - 0.5];
                self.orient
                    .m
                    .map(|r| 0.5 + f64::from(r[0]) * d[0] + f64::from(r[1]) * d[1])
            })
            .map(|v| v as f32)
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        let (w, h) = self.src_size;
        if self.orient.swaps_axes() {
            [h, w]
        } else {
            [w, h]
        }
    }

    fn s_pixel_size(&self) -> Option<[u32; 2]> {
        Some([self.src_size.0, self.src_size.1])
    }

    fn o_to_s_l0(&self, uv: UvO) -> Option<[f64; 2]> {
        self.oriented_to_source(uv.map(f64::from))
    }
}
