//! SPEC-P11 T-P11-02 — CPU tham chiếu cho `shaders/pyramid/downsample2x.wgsl`.

/// Ảnh RGBA linear, hàng nối tiếp (`data[y·w + x]`, `data.len() == w·h`).
#[derive(Debug, Clone, PartialEq)]
pub struct LinearImage {
    pub w: u32,
    pub h: u32,
    pub data: Vec<[f32; 4]>,
}

/// Trung bình 2×2 trong linear (cộng ở f64), cạnh lẻ lặp pixel biên (REQ-P11-01).
#[must_use]
#[allow(clippy::cast_possible_truncation)] // trung bình f32 không vượt miền f32
pub fn downsample2x(src: &LinearImage) -> LinearImage {
    let (w, h) = (src.w.div_ceil(2), src.h.div_ceil(2));
    let at = |x: u32, y: u32| src.data[y as usize * src.w as usize + x as usize];
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x * 2, y * 2)))
        .map(|(x, y)| {
            let (x1, y1) = ((x + 1).min(src.w - 1), (y + 1).min(src.h - 1));
            let q = [at(x, y), at(x1, y), at(x, y1), at(x1, y1)];
            std::array::from_fn(|c| (q.iter().map(|p| f64::from(p[c])).sum::<f64>() * 0.25) as f32)
        })
        .collect();
    LinearImage { w, h, data }
}
