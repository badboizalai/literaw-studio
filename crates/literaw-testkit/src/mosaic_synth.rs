//! Re-mosaic linear RGB ground truth into a single-channel CFA image.

/// Fuji X-Trans 6×6 layout (0 = R, 1 = G, 2 = B).
const XTRANS: [[u8; 6]; 6] = [
    [1, 2, 1, 1, 0, 1],
    [0, 1, 0, 2, 1, 2],
    [1, 2, 1, 1, 0, 1],
    [1, 0, 1, 1, 2, 1],
    [2, 1, 2, 0, 1, 0],
    [1, 0, 1, 1, 2, 1],
];

/// Sensor patterns used by the demosaic golden tests (plan §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    Rggb,
    Bggr,
    Grbg,
    Gbrg,
    XTrans0,
    /// X-Trans shifted 3 px horizontally.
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
    pub fn color_at(self, x: usize, y: usize) -> usize {
        let bayer = |quad: [usize; 4]| quad[(y % 2) * 2 + x % 2];
        match self {
            Self::Rggb => bayer([0, 1, 1, 2]),
            Self::Bggr => bayer([2, 1, 1, 0]),
            Self::Grbg => bayer([1, 0, 2, 1]),
            Self::Gbrg => bayer([1, 2, 0, 1]),
            Self::XTrans0 => usize::from(XTRANS[y % 6][x % 6]),
            Self::XTrans3 => usize::from(XTRANS[y % 6][(x + 3) % 6]),
        }
    }
}

/// Keep only the CFA colour of each pixel.
///
/// # Panics
/// If `rgb.len() != width * height`.
#[must_use]
pub fn remosaic(rgb: &[[f32; 3]], width: usize, height: usize, pattern: Pattern) -> Vec<f32> {
    assert_eq!(rgb.len(), width * height);
    rgb.iter()
        .enumerate()
        .map(|(i, p)| p[pattern.color_at(i % width, i / width)])
        .collect()
}
