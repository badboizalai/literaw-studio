//! D4 Orientation (T-P10-02): bảng EXIF 1–8, quay/lật, hợp và nghịch đảo trong nhóm D4.
//! Nguồn: đặc tả EXIF/TIFF Orientation (bảng 8 phép biến đổi); không tham khảo mã lensfun/RapidRAW/darktable.

use super::Orientation;
use crate::params::Geometry;

impl Orientation {
    /// EXIF 1..=8; giá trị khác ⇒ đồng nhất.
    #[must_use]
    pub fn from_exif(o: u8) -> Self {
        let m = match o {
            2 => [[-1, 0], [0, 1]],
            3 => [[-1, 0], [0, -1]],
            4 => [[1, 0], [0, -1]],
            5 => [[0, 1], [1, 0]],
            6 => [[0, -1], [1, 0]],
            7 => [[0, -1], [-1, 0]],
            8 => [[0, 1], [-1, 0]],
            _ => [[1, 0], [0, 1]],
        };
        Self { m }
    }
    /// Ω = F^{flip_h} ∘ R_{rotate} ∘ E (REQ-P10-08).
    #[must_use]
    pub fn of_image(geometry: &Geometry, exif: u8) -> Self {
        let user = Self::rotate_cw(u8::try_from(geometry.rotate / 90).unwrap_or(0))
            .compose(Self::from_exif(exif));
        if geometry.flip_h {
            Self::flip_h().compose(user)
        } else {
            user
        }
    }
    /// Quay theo chiều kim đồng hồ `quarters` lần 90° (y hướng xuống).
    #[must_use]
    pub fn rotate_cw(quarters: u8) -> Self {
        let m = match quarters % 4 {
            1 => [[0, -1], [1, 0]],
            2 => [[-1, 0], [0, -1]],
            3 => [[0, 1], [-1, 0]],
            _ => [[1, 0], [0, 1]],
        };
        Self { m }
    }
    /// Lật ngang (x → −x).
    #[must_use]
    pub fn flip_h() -> Self {
        Self {
            m: [[-1, 0], [0, 1]],
        }
    }
    /// `self · other`: áp `other` trước, rồi `self`.
    #[must_use]
    pub fn compose(self, other: Self) -> Self {
        let (a, b) = (self.m, other.m);
        let mut m = [[0i8; 2]; 2];
        for (i, row) in m.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = a[i][0] * b[0][j] + a[i][1] * b[1][j];
            }
        }
        Self { m }
    }
    /// Ma trận trực giao ±1 nên nghịch đảo là chuyển vị.
    #[must_use]
    pub fn inverse(self) -> Self {
        let m = self.m;
        Self {
            m: [[m[0][0], m[1][0]], [m[0][1], m[1][1]]],
        }
    }
    #[must_use]
    pub fn swaps_axes(self) -> bool {
        self.m[0][0] == 0
    }
    #[must_use]
    pub fn det(self) -> i8 {
        self.m[0][0] * self.m[1][1] - self.m[0][1] * self.m[1][0]
    }
}
