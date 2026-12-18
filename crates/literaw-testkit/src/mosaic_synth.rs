//! Re-mosaic linear RGB ground truth into a single-channel CFA image.

/// Sensor patterns used by the demosaic golden tests (plan §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    Rggb,
    Bggr,
    Grbg,
    Gbrg,
    XTrans0,
    XTrans3,
}

impl Pattern {
    pub const ALL: [Self; 6] = [
        Self::Rggb,
        Self::Bggr,
        Self::Grbg,
        Self::Gbrg,
        Self::XTrans0,
        Self::XTrans3,
    ];

    /// CFA colour at `(x, y)`: 0 = R, 1 = G, 2 = B.
    #[must_use]
    pub fn color_at(self, _x: usize, _y: usize) -> usize {
        unimplemented!()
    }
}

/// Keep only the CFA colour of each pixel. Panics if `rgb.len() != width * height`.
#[must_use]
pub fn remosaic(_rgb: &[[f32; 3]], _width: usize, _height: usize, _pattern: Pattern) -> Vec<f32> {
    unimplemented!()
}
