//! SPEC-P08 T-P08-01: kiểu LUT và `LookParamsGpu` (khớp `struct LookParams` trong look.wgsl).
//! Clean-room: Adobe Cube LUT Specification 1.0 (2013); Kasson et al. 1995 (tetrahedral).

// Toán lưới LUT: tên biến ngắn theo đặc tả, chỉ số ≤ 65 536 (ép int↔f32 chính xác), `clamp` giữ NaN.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::manual_clamp
)]

/// Giới hạn cứng của parser/resampler LUT (SPEC-P08 plan §2).
pub struct LutLimits;
impl LutLimits {
    pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
    pub const MAX_LINE_BYTES: usize = 1024;
    pub const MIN_3D: u32 = 2;
    pub const MAX_3D: u32 = 129;
    /// > 65 ⇒ resample tetrahedral về 65³ (DEC-060).
    pub const MAX_3D_NATIVE: u32 = 65;
    pub const MIN_1D: u32 = 2;
    pub const MAX_1D: u32 = 65_536;
    pub const HALD_MIN_LEVEL: u32 = 2;
    pub const HALD_MAX_LEVEL: u32 = 16;
    pub const GPU_CACHE_LUTS: usize = 4;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lut1d {
    pub size: u32,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    /// len = size.
    pub data: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lut3d {
    pub size: u32,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    /// len = size³, index = r + g*N + b*N².
    pub data: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CubeFile {
    pub title: Option<String>,
    pub shaper: Option<Lut1d>,
    /// Ít nhất một trong hai là `Some`.
    pub lut3d: Option<Lut3d>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum LutError {
    #[error("lut invalid: {reason:?} (line {line:?})")]
    Invalid {
        reason: LutErrorReason,
        line: Option<u32>,
    },
    #[error("hald invalid: {0}")]
    Hald(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LutErrorReason {
    TooLarge,
    LineTooLong,
    UnknownKeyword,
    DuplicateKeyword,
    SizeOutOfRange,
    CountMismatch,
    NonFinite,
    BadNumber,
    BadDomain,
    ConflictingDomain,
    MissingSize,
}

/// Khớp `LookParams` trong `shaders/color/look.wgsl` (64 B).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LookParamsGpu {
    /// 0
    pub domain_min: [f32; 4],
    /// 16
    pub domain_max: [f32; 4],
    /// 32
    pub amount: f32,
    /// 36
    pub skin_k: f32,
    /// 40
    pub size3d: u32,
    /// 44 (0 = không shaper)
    pub size1d: u32,
    /// 48 (0 srgb, 1 rec709_g24, 2 log)
    pub input_space: u32,
    /// 52
    pub has_mask: u32,
    /// 56
    pub enabled: u32,
    /// 60 (0 lut, 1 color_stack; REQ-P08-30)
    pub skin_scope: u32,
}

const _: () = assert!(core::mem::size_of::<LookParamsGpu>() == 64);

/// Chỉ số ô và phần lẻ của `v` trên lưới `n` nút trải đều `[lo, hi]` (`n ≥ 2`).
fn cell(v: f32, lo: f32, hi: f32, n: u32) -> (usize, f32) {
    // `max`/`min` thay cho `clamp` để NaN → 0.
    let t = ((v - lo) / (hi - lo).max(1e-12)).max(0.0).min(1.0);
    let p = t * (n - 1) as f32;
    let i = (p as usize).min(n as usize - 2);
    (i, p - i as f32)
}

/// Nội suy tetrahedral (REQ-P08-05): phá hòa r>g>b bằng `>=`, khớp `tetra_lookup` WGSL.
///
/// Yêu cầu `l.size ≥ 2` và `l.data.len() == size³` (parser bảo đảm).
pub fn tetra(l: &Lut3d, e: [f32; 3]) -> [f32; 3] {
    let n = l.size as usize;
    let [(r, fr), (g, fg), (b, fb)] =
        [0, 1, 2].map(|c| cell(e[c], l.domain_min[c], l.domain_max[c], l.size));
    let base = r + g * n + b * n * n;
    let (dr, dg, db) = (1, n, n * n);
    // Hai đỉnh giữa trên đường c000 → c111, theo thứ tự phần lẻ giảm dần.
    let (f, first, second) = if fr >= fg {
        if fg >= fb {
            ([fr, fg, fb], dr, dr + dg)
        } else if fr >= fb {
            ([fr, fb, fg], dr, dr + db)
        } else {
            ([fb, fr, fg], db, dr + db)
        }
    } else if fb >= fg {
        ([fb, fg, fr], db, dg + db)
    } else if fb >= fr {
        ([fg, fb, fr], dg, dg + db)
    } else {
        ([fg, fr, fb], dg, dr + dg)
    };
    let v = [0, first, second, dr + dg + db].map(|offset| l.data[base + offset]);
    [0, 1, 2].map(|c| {
        v[0][c]
            + f[0] * (v[1][c] - v[0][c])
            + f[1] * (v[2][c] - v[1][c])
            + f[2] * (v[3][c] - v[2][c])
    })
}

/// Nội suy tuyến tính từng kênh trên miền của LUT 1D (`l.size ≥ 2`).
pub fn lerp1d(l: &Lut1d, e: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|c| {
        let (i, f) = cell(e[c], l.domain_min[c], l.domain_max[c], l.size);
        let (a, b) = (l.data[i][c], l.data[i + 1][c]);
        a + f * (b - a)
    })
}

/// Lấy mẫu lại về lưới `n³` (`n ≥ 2`) bằng [`tetra`], giữ nguyên domain.
/// REQ-P08-04: nơi gọi dùng khi `size > LutLimits::MAX_3D_NATIVE`.
pub fn resample(l: &Lut3d, n: u32) -> Lut3d {
    let at = |k: u32, c: usize| {
        l.domain_min[c] + (l.domain_max[c] - l.domain_min[c]) * (k as f32 / (n - 1) as f32)
    };
    let mut data = Vec::with_capacity((n as usize).pow(3));
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                data.push(tetra(l, [at(r, 0), at(g, 1), at(b, 2)]));
            }
        }
    }
    Lut3d {
        size: n,
        domain_min: l.domain_min,
        domain_max: l.domain_max,
        data,
    }
}
