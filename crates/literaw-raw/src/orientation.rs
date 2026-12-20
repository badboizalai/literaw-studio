//! EXIF orientation 1–8 from LibRaw `sizes.flip` (REQ-P01-02, REQ-P01-04).

/// Rotation/mirror applied to the stored raster to get the upright image.
/// Order: transpose first, then mirror columns, then mirror rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transform {
    pub transpose: bool,
    pub mirror_x: bool,
    pub mirror_y: bool,
}

impl Transform {
    /// Transform for EXIF orientation `exif` (1..=8); `None` otherwise.
    #[must_use]
    pub const fn from_exif(exif: u8) -> Option<Self> {
        let (transpose, mirror_x, mirror_y) = match exif {
            1 => (false, false, false),
            2 => (false, true, false),
            3 => (false, true, true),
            4 => (false, false, true),
            5 => (true, false, false),
            6 => (true, true, false),
            7 => (true, true, true),
            8 => (true, false, true),
            _ => return None,
        };
        Some(Self {
            transpose,
            mirror_x,
            mirror_y,
        })
    }

    /// Upright `(row, col)` of stored `(row, col)` in a stored raster of `h × w`.
    /// Requires `row < h` and `col < w`.
    #[must_use]
    pub const fn map(self, h: usize, w: usize, row: usize, col: usize) -> (usize, usize) {
        let (mut r, mut c, mut h, mut w) = (row, col, h, w);
        if self.transpose {
            (r, c) = (c, r);
            (h, w) = (w, h);
        }
        if self.mirror_x {
            c = w - 1 - c;
        }
        if self.mirror_y {
            r = h - 1 - r;
        }
        (r, c)
    }
}

/// LibRaw `sizes.flip` (0/3/5/6) → EXIF orientation; other values are unknown.
#[must_use]
pub const fn flip_to_exif(flip: i32) -> Option<u8> {
    match flip {
        0 => Some(1),
        3 => Some(3),
        5 => Some(8),
        6 => Some(6),
        _ => None,
    }
}
