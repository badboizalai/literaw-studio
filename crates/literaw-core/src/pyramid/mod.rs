//! SPEC-P11 T-P11-02 — `PreviewPyramid` L1..L4 (REQ-P11-01).
//!
//! L0 không bao giờ được giữ toàn khung; tile L0 thuộc `ViewportRenderer` (T-P11-05).

pub mod build;
pub mod cpu_ref;
pub mod level;

pub use cpu_ref::{LinearImage, downsample2x};

/// Level nhỏ nhất (1/16).
const MAX_LEVEL: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PyramidError {
    #[error("invalid pyramid level {0}")]
    InvalidLevel(u8),
    #[error("source size does not match pyramid level {0}")]
    SizeMismatch(u8),
}

/// Pyramid của một session, lưu trên RAM (đường CPU).
#[derive(Debug)]
pub struct PreviewPyramid {
    w: u32,
    h: u32,
    levels: [Option<LinearImage>; MAX_LEVEL as usize], // levels[i] = L(i+1)
}

impl PreviewPyramid {
    /// `w × h`: kích thước L0.
    #[must_use]
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            levels: Default::default(),
        }
    }

    /// `ceil(w/2^k) × ceil(h/2^k)`; `level` > 4 kẹp về 4.
    #[must_use]
    pub fn dims(&self, level: u8) -> (u32, u32) {
        let d = 1 << level.min(MAX_LEVEL);
        (self.w.div_ceil(d), self.h.div_ceil(d))
    }

    /// Ảnh của L1..L4 nếu đang thường trú.
    #[must_use]
    pub fn level(&self, level: u8) -> Option<&LinearImage> {
        self.levels
            .get(usize::from(level.checked_sub(1)?))?
            .as_ref()
    }

    #[must_use]
    pub fn has_level(&self, level: u8) -> bool {
        self.level(level).is_some()
    }

    /// Dựng các level dưới `src_level` từ ảnh demosaic (0 = full, 1 = half-size) và thay
    /// toàn bộ pyramid cũ. `src` ở L0 chỉ được đọc, không giữ lại.
    ///
    /// # Errors
    /// Level > 4, hoặc kích thước `src` khác `dims(src_level)`; pyramid cũ giữ nguyên.
    pub fn build_from(&mut self, src_level: u8, src: &LinearImage) -> Result<(), PyramidError> {
        if src_level > MAX_LEVEL {
            return Err(PyramidError::InvalidLevel(src_level));
        }
        let len = src.w as usize * src.h as usize;
        if (src.w, src.h) != self.dims(src_level) || src.data.len() != len {
            return Err(PyramidError::SizeMismatch(src_level));
        }
        self.levels = Default::default();
        let first = usize::from(src_level);
        if first > 0 {
            self.levels[first - 1] = Some(src.clone());
        }
        for i in first..self.levels.len() {
            let prev = if i == first {
                Some(src)
            } else {
                self.levels[i - 1].as_ref()
            };
            self.levels[i] = prev.map(downsample2x);
        }
        Ok(())
    }

    #[must_use]
    pub fn resident_bytes(&self) -> u64 {
        self.levels
            .iter()
            .flatten()
            .map(|i| std::mem::size_of_val(i.data.as_slice()) as u64)
            .sum()
    }

    /// Giải phóng mọi level nhỏ hơn `keep_from` (REQ-P11-11).
    pub fn trim(&mut self, keep_from: u8) {
        let n = usize::from(keep_from.saturating_sub(1)).min(self.levels.len());
        self.levels[..n].fill(None);
    }
}
