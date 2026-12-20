//! Active-area copy + CFA normalization to the active-area origin (REQ-P01-02, REQ-P01-03).

use crate::source::RawError;

/// LibRaw `filters` value marking an X-Trans 6×6 sensor.
const FILTERS_XTRANS: u32 = 9;
/// LibRaw `filters` values below this are special layouts (Leaf 16×16, Fuji 45° ...), not Bayer.
const FILTERS_BAYER_MIN: u32 = 1000;
/// Window sampled from LibRaw to prove the pattern really has period 2 / 6.
const SAMPLE: u32 = 12;

/// CFA pattern at the (0,0) origin of the active area. Colors: 0=R, 1=G, 2=B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cfa {
    Bayer([[u8; 2]; 2]),
    XTrans([[u8; 6]; 6]),
    /// No CFA — only together with `RawImage.linear = Some` (DNG LinearRaw, Q-P03-04).
    None,
}

impl Cfa {
    /// Pattern period: 2 (Bayer), 6 (X-Trans), 1 (None).
    #[must_use]
    pub const fn period(&self) -> usize {
        match self {
            Self::Bayer(_) => 2,
            Self::XTrans(_) => 6,
            Self::None => 1,
        }
    }

    /// Color at `(row, col)` of the active area; periodic in `period()`. `None` → 1 (G).
    #[must_use]
    pub fn color_at(&self, row: u32, col: u32) -> u8 {
        match self {
            Self::Bayer(m) => m[(row % 2) as usize][(col % 2) as usize],
            Self::XTrans(m) => m[(row % 6) as usize][(col % 6) as usize],
            Self::None => 1,
        }
    }

    /// Pattern of the mosaic cropped at `(dy, dx)`: `shifted(a).shifted(b) == shifted(a + b)`.
    #[must_use]
    pub fn shifted(&self, dy: u32, dx: u32) -> Self {
        let p = u32::try_from(self.period()).unwrap_or(1);
        let (dy, dx) = (dy % p, dx % p);
        match self {
            Self::Bayer(_) => Self::Bayer(grid(|r, c| self.color_at(r + dy, c + dx))),
            Self::XTrans(_) => Self::XTrans(grid(|r, c| self.color_at(r + dy, c + dx))),
            Self::None => Self::None,
        }
    }

    /// Canonical descriptor for sidecar/log: `"RGGB"`, `"BGGR"`, … or `"XTRANS:<36 chars>"`.
    #[must_use]
    pub fn descriptor(&self) -> String {
        let letters = |cells: &[u8]| -> String {
            cells
                .iter()
                .map(|&c| match c {
                    0 => 'R',
                    1 => 'G',
                    2 => 'B',
                    _ => '?',
                })
                .collect()
        };
        match self {
            Self::Bayer(m) => letters(m.as_flattened()),
            Self::XTrans(m) => format!("XTRANS:{}", letters(m.as_flattened())),
            Self::None => "NONE".to_owned(),
        }
    }

    /// Builds the pattern from LibRaw `idata.filters`/`idata.colors` and a `libraw_COLOR`-style
    /// lookup in active-area coordinates (plan §2 step 6: never derive phase from `filters` +
    /// margin). G2 (3) folds into G (1).
    ///
    /// Returns `None` for unsupported CFAs (Foveon/no CFA, CYGM, monochrome, Leaf/Fuji special
    /// layouts, non-periodic data); the decoder maps that to `Unsupported { reason: "cfa" }`.
    #[must_use]
    pub fn from_layout(filters: u32, colors: i32, color: impl Fn(u32, u32) -> i32) -> Option<Self> {
        if colors != 3 {
            return None;
        }
        let cfa = match filters {
            FILTERS_XTRANS => Self::XTrans(grid(|r, c| fold(color(r, c)))),
            f if f >= FILTERS_BAYER_MIN => Self::Bayer(grid(|r, c| fold(color(r, c)))),
            _ => return None,
        };
        let valid = (0..SAMPLE).all(|r| {
            (0..SAMPLE).all(|c| {
                u8::try_from(color(r, c))
                    .is_ok_and(|v| v <= 3 && fold(i32::from(v)) == cfa.color_at(r, c))
            })
        });
        valid.then_some(cfa)
    }
}

/// Maps a LibRaw color index to R/G/B (G2 = 3 → G); out-of-range values become an invalid 255.
fn fold(c: i32) -> u8 {
    match u8::try_from(c) {
        Ok(v @ 0..=2) => v,
        Ok(3) => 1,
        _ => u8::MAX,
    }
}

#[allow(clippy::cast_possible_truncation)] // N ≤ 6
fn grid<const N: usize>(f: impl Fn(u32, u32) -> u8) -> [[u8; N]; N] {
    std::array::from_fn(|r| std::array::from_fn(|c| f(r as u32, c as u32)))
}

/// Copies the active area (`width × height` at `top`/`left` margins) out of LibRaw's
/// `raw_image` whose rows are `raw_pitch_bytes` apart. `mosaic[0] == raw[top*pitch + left]`.
///
/// # Errors
/// [`RawError::Corrupt`] when the geometry does not fit inside `raw`.
pub fn copy_active(
    raw: &[u16],
    raw_pitch_bytes: usize,
    top: usize,
    left: usize,
    width: usize,
    height: usize,
) -> Result<Vec<u16>, RawError> {
    let bad = RawError::Corrupt {
        reason: "active area",
        partial: false,
    };
    if width == 0 || height == 0 {
        return Ok(Vec::new());
    }
    if !raw_pitch_bytes.is_multiple_of(2) {
        return Err(bad);
    }
    let pitch = raw_pitch_bytes / 2;
    let row_end = left.checked_add(width).filter(|&e| e <= pitch);
    let last = top
        .checked_add(height - 1)
        .and_then(|r| r.checked_mul(pitch))
        .zip(row_end)
        .and_then(|(start, end)| start.checked_add(end))
        .filter(|&end| end <= raw.len());
    if last.is_none() {
        return Err(bad);
    }
    let mut out = Vec::with_capacity(width * height);
    for r in top..top + height {
        let start = r * pitch + left;
        out.extend_from_slice(&raw[start..start + width]);
    }
    Ok(out)
}
