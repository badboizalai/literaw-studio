//! Đoạn thẳng nền: phát hiện (Canny + Hough xác suất), loại người, cache theo ảnh, độ cong TLS và
//! `protect_lines` (`REQ-R05-12..14`, `warp-math.md` §7).
//!
//! Clean-room: Canny (1986), Hough xác suất tiến triển (Matas, Galambos & Kittler 2000), biến đổi
//! khoảng cách Euclide chính xác (Felzenszwalb & Huttenlocher 2012), hồi quy trực giao TLS 2×2.
//! Không sử dụng mã LSD (AGPL).
#![allow(clippy::many_single_char_names)] // ký hiệu toán theo contract
use std::collections::VecDeque;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex};

use literaw_ai::face::{Affine2, LANDMARK_COUNT, PointN, regions as r};
use literaw_ai::parsing::{MaskClass, MaskPlane, MaskSet};

use super::field::{ELLIPSE, smoothstep};
use super::mls::mls_offset;
use super::{ControlSet, FaceFrame, FieldGrid, MlsMode, V2, epsilon, falloff};

/// Độ dài tối thiểu tuyệt đối của đoạn thẳng nền ở ảnh analysis, px (REQ-R05-12).
pub const MIN_LINE_LEN_PX: f32 = 40.0;

/// Tham số Canny và Hough xác suất theo `warp-math.md` §7.
const CANNY_SIGMA: f32 = 1.4;
const CANNY_RADIUS: usize = 4;
const CANNY_HIST_BINS: usize = 1024;
/// Ngưỡng sàn trên gradient chuẩn hóa (Sobel / 8) để ảnh nền phẳng không bắt nhiễu làm tròn.
const CANNY_HIGH_FLOOR: f32 = 0.008;
const HOUGH_THETA_BINS: usize = 360; // bước 0,5°
const HOUGH_ANGLE_HALF_BINS: i32 = 12; // ±6° quanh pháp tuyến gradient
const HOUGH_MAX_GAP: i32 = 3; // khe ≤ 3 px
const MERGE_COS_MIN: f64 = 0.999_847_695_156_391_3; // cos(1°)
const MERGE_DIST_MAX: f64 = 2.0; // khoảng cách ⟂ ≤ 2 px
const MERGE_GAP_MAX: f64 = 16.0; // chỉ nối khe nhỏ trên nền, không bắc qua người
const BEND_SAMPLES: usize = 32;
const PERSON_MASK_DILATE_PX: i32 = 3;
const PROTECT_RADIUS_RATIO: f64 = 0.04;
const INFLUENCE_THRESH_EXPORT_PX: f64 = 0.25;

/// Tập đoạn thẳng nền phát hiện trên ảnh analysis A01 (`warp-math.md` §7).
#[derive(Debug, Clone, PartialEq)]
pub struct LineSet {
    /// Đoạn `[a, b]` trong toạ độ pixel ảnh analysis.
    pub segments: Vec<[V2; 2]>,
    /// Tỉ lệ `độ phân giải export / độ phân giải analysis`.
    pub analysis_to_export: f64,
}

/// Kết quả đo độ cong các đoạn thẳng nền (REQ-R05-13).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LineBend {
    pub max_px: f32,
    pub count: u32,
}

/// Khóa cache đoạn thẳng theo ảnh: không phụ thuộc tham số liquify (REQ-R05-12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineCacheKey {
    pub a01_hash: [u8; 32],
    pub excl_hash: [u8; 32],
}

impl LineCacheKey {
    /// Băm bộ đệm độ chói A01 và mask loại người để tạo khóa cache tất định.
    #[must_use]
    pub fn from_buffers(luma: &[f32], person_excl: &[f32]) -> Self {
        let hash_f32 = |data: &[f32]| -> [u8; 32] {
            let mut h = blake3::Hasher::new();
            h.update(&(data.len() as u64).to_le_bytes());
            h.update(bytemuck::cast_slice(data));
            *h.finalize().as_bytes()
        };
        Self {
            a01_hash: hash_f32(luma),
            excl_hash: hash_f32(person_excl),
        }
    }
}

/// Cache đoạn thẳng theo ảnh, giới hạn dung lượng để giữ RAM ổn định.
#[derive(Debug)]
pub struct LineCache {
    capacity: usize,
    entries: Mutex<VecDeque<(LineCacheKey, Arc<LineSet>)>>,
}

impl Default for LineCache {
    fn default() -> Self {
        Self::new(16)
    }
}

impl LineCache {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: Mutex::new(VecDeque::new()),
        }
    }

    /// Trả kết quả đã cache cho `key` hoặc chạy `detect` một lần và lưu lại.
    pub fn get_or_detect(
        &self,
        key: LineCacheKey,
        analysis_to_export: f64,
        detect: impl FnOnce() -> Vec<[V2; 2]>,
    ) -> Arc<LineSet> {
        {
            let guard = self
                .entries
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some((_, cached)) = guard.iter().find(|(k, _)| *k == key) {
                if cached.analysis_to_export.to_bits() == analysis_to_export.to_bits() {
                    return Arc::clone(cached);
                }
                return Arc::new(LineSet {
                    segments: cached.segments.clone(),
                    analysis_to_export,
                });
            }
        }
        let detected = Arc::new(LineSet {
            segments: detect(),
            analysis_to_export,
        });
        let mut guard = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, cached)) = guard.iter().find(|(k, _)| *k == key) {
            if cached.analysis_to_export.to_bits() == analysis_to_export.to_bits() {
                return Arc::clone(cached);
            }
            return Arc::new(LineSet {
                segments: cached.segments.clone(),
                analysis_to_export,
            });
        }
        if guard.len() >= self.capacity {
            guard.pop_front();
        }
        guard.push_back((key, Arc::clone(&detected)));
        detected
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Ngưỡng độ dài tối thiểu theo bề rộng mặt analysis: `max(0,15·W; 40 px)` (REQ-R05-12).
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn min_line_length(face_w_analysis: f64) -> f32 {
    (0.15 * face_w_analysis).max(f64::from(MIN_LINE_LEN_PX)) as f32
}

/// Loại pixel người từ `MaskClass::Person`: `person ≥ 0,5` giãn 3 px trên lưới analysis.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
pub fn person_exclusion_from_mask(mask: &MaskPlane, w: u32, h: u32) -> Vec<f32> {
    let n = (w as usize).saturating_mul(h as usize);
    if n == 0
        || mask.w == 0
        || mask.h == 0
        || mask.data.len() != (mask.w as usize) * (mask.h as usize)
    {
        return vec![0.0; n];
    }

    let mut binary = vec![0u8; n];
    let same_grid = mask.w == w
        && mask.h == h
        && (mask.to_analysis.m[0][0] - 1.0 / w as f32).abs() < 1e-6
        && mask.to_analysis.m[0][1].abs() < 1e-6
        && mask.to_analysis.m[0][2].abs() < 1e-6
        && mask.to_analysis.m[1][0].abs() < 1e-6
        && (mask.to_analysis.m[1][1] - 1.0 / h as f32).abs() < 1e-6
        && mask.to_analysis.m[1][2].abs() < 1e-6;

    if same_grid {
        for (dst, &src) in binary.iter_mut().zip(mask.data.iter()) {
            // α = src / 255 ≥ 0,5 ⇔ src ≥ 128
            *dst = u8::from(src >= 128);
        }
    } else if let Some(inv) = invert_affine2(&mask.to_analysis) {
        let inv_w = 1.0 / w as f32;
        let inv_h = 1.0 / h as f32;
        for y in 0..h {
            let ny = (y as f32 + 0.5) * inv_h;
            let row = (y as usize) * (w as usize);
            for x in 0..w {
                let nx = (x as f32 + 0.5) * inv_w;
                let uv = inv.apply(PointN { x: nx, y: ny });
                let val = sample_plane_bilinear(&mask.data, mask.w, mask.h, uv.x - 0.5, uv.y - 0.5);
                binary[row + x as usize] = u8::from(val >= 127.5);
            }
        }
    } else {
        return vec![0.0; n];
    }

    dilate_binary_disk(&binary, w as usize, h as usize, PERSON_MASK_DILATE_PX)
}

/// Fallback khi thiếu `MaskClass::Person`: loại `face_oval` giãn `0,1·W` và dải cổ hình học
/// (`cằm → cằm + 0,6·H`, rộng `1,1·W`) của mọi mặt đã phát hiện.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
pub fn person_exclusion_from_faces(faces: &[(&FaceFrame, &[V2])], w: u32, h: u32) -> Vec<f32> {
    let n = (w as usize).saturating_mul(h as usize);
    let mut excl = vec![0.0f32; n];
    if n == 0 {
        return excl;
    }
    let wi = w as i32;
    let hi = h as i32;

    for &(frame, px) in faces {
        if px.len() != LANDMARK_COUNT || !frame.w.is_finite() || !frame.h.is_finite() {
            continue;
        }
        let poly: Vec<V2> = r::FACE_OVAL.iter().map(|&i| px[usize::from(i)]).collect();
        let chin_y = poly
            .iter()
            .map(|&p| frame.to_axes(p).y)
            .fold(f64::NEG_INFINITY, f64::max);
        let dilate_r = 0.1 * frame.w;
        let neck_half_w = 0.55 * frame.w; // rộng 1,1·W
        let neck_bot_y = chin_y + 0.6 * frame.h;

        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut include_pt = |p: V2, pad: f64| {
            min_x = min_x.min(p.x - pad);
            min_y = min_y.min(p.y - pad);
            max_x = max_x.max(p.x + pad);
            max_y = max_y.max(p.y + pad);
        };
        for &p in &poly {
            include_pt(p, dilate_r + 1.0);
        }
        for &(ax, ay) in &[
            (-neck_half_w, chin_y),
            (neck_half_w, chin_y),
            (-neck_half_w, neck_bot_y),
            (neck_half_w, neck_bot_y),
        ] {
            let p = frame.c + frame.x_hat * ax + frame.y_hat * ay;
            include_pt(p, 1.0);
        }

        let x0 = (min_x.floor() as i32).clamp(0, wi - 1) as usize;
        let y0 = (min_y.floor() as i32).clamp(0, hi - 1) as usize;
        let x1 = (max_x.ceil() as i32).clamp(0, wi - 1) as usize;
        let y1 = (max_y.ceil() as i32).clamp(0, hi - 1) as usize;
        if x1 < x0 || y1 < y0 {
            continue;
        }
        let bw = x1 - x0 + 1;
        let bh = y1 - y0 + 1;

        let mut seed = vec![false; bw * bh];
        rasterize_polygon(&poly, x0, y0, bw, bh, &mut seed);
        let dist_sq = edt_2d_sq(&seed, bw, bh);
        let r2 = (dilate_r * dilate_r) as f32;

        for ly in 0..bh {
            let gy = y0 + ly;
            let row_excl = gy * (w as usize);
            let row_dt = ly * bw;
            for lx in 0..bw {
                if dist_sq[row_dt + lx] <= r2 {
                    excl[row_excl + x0 + lx] = 1.0;
                    continue;
                }
                let p = V2::new((x0 + lx) as f64, gy as f64);
                let a = frame.to_axes(p);
                if a.y >= chin_y && a.y <= neck_bot_y && a.x.abs() <= neck_half_w {
                    excl[row_excl + x0 + lx] = 1.0;
                }
            }
        }
    }
    excl
}

/// Dựng mask loại người: ưu tiên `MaskClass::Person` trong `MaskSet`, rơi về hình học mặt/cổ.
#[must_use]
pub fn build_person_exclusion(
    mask_set: Option<&MaskSet>,
    faces: &[(&FaceFrame, &[V2])],
    w: u32,
    h: u32,
) -> Vec<f32> {
    if let Some(plane) = mask_set.and_then(|ms| ms.plane(MaskClass::Person, None)) {
        return person_exclusion_from_mask(&plane, w, h);
    }
    person_exclusion_from_faces(faces, w, h)
}

/// Đọc giá trị `person_excl` tại điểm pixel ảnh analysis `p` (song tuyến, 0 ngoài ảnh).
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
pub fn sample_exclusion(excl: &[f32], w: u32, h: u32, p: V2) -> f64 {
    if w == 0
        || h == 0
        || excl.len() != (w as usize).saturating_mul(h as usize)
        || !p.x.is_finite()
        || !p.y.is_finite()
        || p.x < 0.0
        || p.y < 0.0
        || p.x > f64::from(w - 1)
        || p.y > f64::from(h - 1)
    {
        return 0.0;
    }
    let wu = w as usize;
    let x0 = p.x.floor() as usize;
    let y0 = p.y.floor() as usize;
    let x1 = (x0 + 1).min(wu - 1);
    let y1 = (y0 + 1).min((h as usize) - 1);
    let fx = p.x - x0 as f64;
    let fy = p.y - y0 as f64;
    let at = |x: usize, y: usize| f64::from(excl[y * wu + x]);
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bot = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    (top * (1.0 - fy) + bot * fy).clamp(0.0, 1.0)
}

/// Phát hiện đoạn thẳng nền trên ảnh độ chói analysis A01 (`REQ-R05-12`, `warp-math.md` §7).
///
/// Canny (σ = 1,4 px, ngưỡng trễ phân vị gradient 80/95 %) → Hough xác suất (ρ = 1 px, θ = 0,5°,
/// khe ≤ 3 px) → gộp đoạn cộng tuyến (Δθ ≤ 1°, khoảng cách ≤ 2 px). Kết quả tất định theo đầu vào.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn detect_lines(
    luma: &[f32],
    w: u32,
    h: u32,
    person_excl: &[f32],
    min_len_px: f32,
) -> Vec<[V2; 2]> {
    let wu = w as usize;
    let hu = h as usize;
    let n = wu.saturating_mul(hu);
    if wu < 3 || hu < 3 || luma.len() != n || !min_len_px.is_finite() || min_len_px <= 0.0 {
        return Vec::new();
    }
    let has_excl = person_excl.len() == n;
    let excl_slice = if has_excl { person_excl } else { &[] };

    let blurred = gaussian_blur_separable(luma, wu, hu);
    let canny = canny_edges(&blurred, wu, hu, excl_slice);
    if canny.points.is_empty() {
        return Vec::new();
    }

    let raw = probabilistic_hough(&canny, wu, hu, f64::from(min_len_px));
    merge_collinear(raw, excl_slice, wu, hu, f64::from(min_len_px))
}

/// Hộp vùng ảnh hưởng (`‖u‖` > 0,25 px full-res, giãn `pad_px`) theo toạ độ pixel của lưới.
#[must_use]
pub fn influence_bbox(grid: &FieldGrid, grid_to_export: f64, pad_px: f64) -> Option<[V2; 2]> {
    if grid.n < 2 || !grid_to_export.is_finite() || grid_to_export <= 0.0 {
        return None;
    }
    let n = usize::from(grid.n);
    let at = |k: u16| 2.0 * f64::from(k) / f64::from(grid.n - 1) - 1.0;
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut any = false;
    for j in 0..grid.n {
        for i in 0..grid.n {
            let [ux, uy] = grid.u[usize::from(j) * n + usize::from(i)];
            let mag = f64::from(ux).hypot(f64::from(uy)) * grid_to_export;
            if mag > INFLUENCE_THRESH_EXPORT_PX {
                let p = grid
                    .frame
                    .to_px(V2::new(at(i) * ELLIPSE.x, at(j) * ELLIPSE.y));
                min_x = min_x.min(p.x);
                min_y = min_y.min(p.y);
                max_x = max_x.max(p.x);
                max_y = max_y.max(p.y);
                any = true;
            }
        }
    }
    if !any {
        return None;
    }
    let pad = pad_px.max(0.0);
    Some([
        V2::new(min_x - pad, min_y - pad),
        V2::new(max_x + pad, max_y + pad),
    ])
}

/// Lọc các đoạn đủ độ dài tối thiểu và giao với hộp vùng ảnh hưởng.
#[must_use]
pub fn segments_in_bbox(segments: &[[V2; 2]], min_len_px: f64, bbox: [V2; 2]) -> Vec<[V2; 2]> {
    let min_len = min_len_px.max(0.0);
    segments
        .iter()
        .copied()
        .filter(|&[a, b]| (b - a).norm() >= min_len && segment_intersects_aabb(a, b, bbox))
        .collect()
}

/// Độ cong một đoạn thẳng (px ở độ phân giải export) sau ánh xạ thuận `forward` (REQ-R05-13).
///
/// Lấy 32 điểm đều trên đoạn, ánh xạ thuận qua `forward`, khớp đường thẳng TLS và trả khoảng cách
/// vuông góc lớn nhất nhân `scale_to_export`.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn segment_bend_px(seg: [V2; 2], scale_to_export: f64, forward: impl Fn(V2) -> V2) -> f64 {
    let [a, b] = seg;
    let ab = b - a;
    let mut pts = [V2::default(); BEND_SAMPLES];
    let mut mean = V2::default();
    for (k, dst) in pts.iter_mut().enumerate() {
        let t = k as f64 / (BEND_SAMPLES - 1) as f64;
        let q = forward(a + ab * t);
        *dst = q;
        mean = mean + q;
    }
    mean = mean * (1.0 / BEND_SAMPLES as f64);

    let (mut cxx, mut cxy, mut cyy) = (0.0, 0.0, 0.0);
    for &q in &pts {
        let d = q - mean;
        cxx += d.x * d.x;
        cxy += d.x * d.y;
        cyy += d.y * d.y;
    }
    if cxx + cyy <= 1e-18 {
        return 0.0;
    }
    let theta = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
    let normal = V2::new(-theta.sin(), theta.cos());
    let max_perp = pts
        .iter()
        .map(|&q| (q - mean).dot(normal).abs())
        .fold(0.0, f64::max);
    max_perp * scale_to_export
}

/// Ngưỡng đoạn "cong": `bend > max(2 px; 0,004·độ dài export)` (REQ-R05-13).
#[must_use]
pub fn is_segment_bent(bend_export_px: f64, len_export_px: f64) -> bool {
    bend_export_px > 2.0_f64.max(0.004 * len_export_px)
}

/// Đo độ cong lớn nhất và số đoạn cong cho toàn bộ tập đoạn (REQ-R05-13).
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn measure_line_bend(lines: &LineSet, forward: impl Fn(V2) -> V2) -> LineBend {
    let mut max_px = 0.0f64;
    let mut count = 0u32;
    for &seg in &lines.segments {
        let bend = segment_bend_px(seg, lines.analysis_to_export, &forward);
        if bend > max_px {
            max_px = bend;
        }
        let len_export = (seg[1] - seg[0]).norm() * lines.analysis_to_export;
        if is_segment_bent(bend, len_export) {
            count = count.saturating_add(1);
        }
    }
    LineBend {
        max_px: max_px as f32,
        count,
    }
}

/// Trọng số bảo vệ đường thẳng `ω(v)` tại một điểm (`REQ-R05-14`, `warp-math.md` §7):
/// `ω(v) = max_đoạn (1 − smoothstep(0,5; 1,0; dist(v, đoạn)/radius)) · (1 − person_excl)`.
#[must_use]
pub fn protect_weight(v: V2, segments: &[[V2; 2]], radius: f64, person_excl: f64) -> f64 {
    let bg = 1.0 - person_excl.clamp(0.0, 1.0);
    if segments.is_empty() || radius <= 0.0 || bg <= 0.0 {
        return 0.0;
    }
    let min_d = segments
        .iter()
        .map(|&[a, b]| dist_point_segment(v, a, b))
        .fold(f64::INFINITY, f64::min);
    (1.0 - smoothstep(0.5, 1.0, min_d / radius)) * bg
}

/// Nhân trường trên lưới với `1 − ω(v)` trước bước kiểm Jacobian (`REQ-R05-14`).
#[allow(clippy::cast_possible_truncation)]
pub fn apply_protect_lines(
    grid: &mut FieldGrid,
    segments_in_field: &[[V2; 2]],
    person_excl: impl Fn(V2) -> f64,
) {
    if segments_in_field.is_empty() || grid.n < 2 {
        return;
    }
    let radius = PROTECT_RADIUS_RATIO * grid.frame.w;
    if radius <= 0.0 {
        return;
    }
    let n = usize::from(grid.n);
    let at = |k: u16| 2.0 * f64::from(k) / f64::from(grid.n - 1) - 1.0;
    for j in 0..grid.n {
        for i in 0..grid.n {
            let idx = usize::from(j) * n + usize::from(i);
            if grid.u[idx] == [0.0, 0.0] {
                continue;
            }
            let node = grid
                .frame
                .to_px(V2::new(at(i) * ELLIPSE.x, at(j) * ELLIPSE.y));
            let w = protect_weight(node, segments_in_field, radius, person_excl(node));
            if w > 0.0 {
                let keep = (1.0 - w) as f32;
                grid.u[idx][0] *= keep;
                grid.u[idx][1] *= keep;
            }
        }
    }
}

/// Ánh xạ thuận `f(v)` gồm falloff elip và (tùy chọn) `protect_lines`.
#[must_use]
pub fn forward_protected(
    frame: &FaceFrame,
    c: &ControlSet,
    mode: MlsMode,
    v: V2,
    protect_segments: Option<&[[V2; 2]]>,
    person_excl: f64,
) -> V2 {
    let f = frame.to_face(v);
    let phi = falloff((f.x / ELLIPSE.x).hypot(f.y / ELLIPSE.y));
    if phi == 0.0 {
        return v;
    }
    let mut d = mls_offset(&c.p, &c.q, v, epsilon(frame), mode) * phi;
    if let Some(segs) = protect_segments {
        let w = protect_weight(v, segs, PROTECT_RADIUS_RATIO * frame.w, person_excl);
        d = d * (1.0 - w);
    }
    v + d
}

// ───────────────────── Hình học & biến đổi khoảng cách ─────────────────────

fn dist_point_segment(p: V2, a: V2, b: V2) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    if l2 <= 1e-18 {
        return (p - a).norm();
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    (p - (a + ab * t)).norm()
}

fn segment_intersects_aabb(a: V2, b: V2, bbox: [V2; 2]) -> bool {
    let [lo, hi] = bbox;
    let d = b - a;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for (p0, dp, min_b, max_b) in [(a.x, d.x, lo.x, hi.x), (a.y, d.y, lo.y, hi.y)] {
        if dp.abs() <= 1e-12 {
            if p0 < min_b || p0 > max_b {
                return false;
            }
        } else {
            let inv = 1.0 / dp;
            let mut ta = (min_b - p0) * inv;
            let mut tb = (max_b - p0) * inv;
            if ta > tb {
                std::mem::swap(&mut ta, &mut tb);
            }
            t0 = t0.max(ta);
            t1 = t1.min(tb);
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

fn invert_affine2(a: &Affine2) -> Option<Affine2> {
    let [[a00, a01, a02], [a10, a11, a12]] = a.m;
    let det = f64::from(a00) * f64::from(a11) - f64::from(a01) * f64::from(a10);
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let i00 = f64::from(a11) * inv;
    let i01 = -f64::from(a01) * inv;
    let i10 = -f64::from(a10) * inv;
    let i11 = f64::from(a00) * inv;
    let i02 = -(i00 * f64::from(a02) + i01 * f64::from(a12));
    let i12 = -(i10 * f64::from(a02) + i11 * f64::from(a12));
    #[allow(clippy::cast_possible_truncation)]
    Some(Affine2 {
        m: [
            [i00 as f32, i01 as f32, i02 as f32],
            [i10 as f32, i11 as f32, i12 as f32],
        ],
    })
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn sample_plane_bilinear(data: &[u8], w: u32, h: u32, x: f32, y: f32) -> f32 {
    if !x.is_finite() || !y.is_finite() || x < -0.5 || y < -0.5 || x > w as f32 || y > h as f32 {
        return 0.0;
    }
    let cx = x.clamp(0.0, (w - 1) as f32);
    let cy = y.clamp(0.0, (h - 1) as f32);
    let x0 = cx.floor() as usize;
    let y0 = cy.floor() as usize;
    let x1 = (x0 + 1).min(w as usize - 1);
    let y1 = (y0 + 1).min(h as usize - 1);
    let fx = cx - x0 as f32;
    let fy = cy - y0 as f32;
    let wu = w as usize;
    let at = |px: usize, py: usize| f32::from(data[py * wu + px]);
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bot = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    top * (1.0 - fy) + bot * fy
}

/// Giãn mask nhị phân bằng đĩa Euclide bán kính `r` px; chỉ đóng dấu tại pixel biên.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
fn dilate_binary_disk(binary: &[u8], w: usize, h: usize, r: i32) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    let mut offsets = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                offsets.push((dx, dy));
            }
        }
    }
    let wi = w as i32;
    let hi = h as i32;
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            if binary[row + x] == 0 {
                continue;
            }
            out[row + x] = 1.0;
            let boundary = x == 0
                || x + 1 == w
                || y == 0
                || y + 1 == h
                || binary[row + x - 1] == 0
                || binary[row + x + 1] == 0
                || binary[(y - 1) * w + x] == 0
                || binary[(y + 1) * w + x] == 0;
            if !boundary {
                continue;
            }
            let xi = x as i32;
            let yi = y as i32;
            for &(dx, dy) in &offsets {
                let nx = xi + dx;
                let ny = yi + dy;
                if nx >= 0 && nx < wi && ny >= 0 && ny < hi {
                    out[(ny as usize) * w + (nx as usize)] = 1.0;
                }
            }
        }
    }
    out
}

/// Tô đa giác theo dòng quét (quy tắc chẵn-lẻ) vào lưới cục bộ `(x0, y0, bw, bh)`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn rasterize_polygon(poly: &[V2], x0: usize, y0: usize, bw: usize, bh: usize, out: &mut [bool]) {
    let n = poly.len();
    if n < 3 {
        return;
    }
    let mut xs = Vec::with_capacity(16);
    for ly in 0..bh {
        let y = (y0 + ly) as f64 + 0.5;
        xs.clear();
        let mut j = n - 1;
        for i in 0..n {
            let (a, b) = (poly[i], poly[j]);
            if (a.y > y) != (b.y > y) {
                let x = a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y);
                xs.push(x);
            }
            j = i;
        }
        xs.sort_by(f64::total_cmp);
        let row = ly * bw;
        for pair in xs.chunks_exact(2) {
            let lo = (pair[0].ceil() as isize - x0.cast_signed()).max(0) as usize;
            let hi = (pair[1].floor() as isize - x0.cast_signed()).min(bw.cast_signed() - 1);
            if hi >= lo.cast_signed() {
                for lx in lo..=(hi as usize) {
                    out[row + lx] = true;
                }
            }
        }
    }
}

/// Biến đổi khoảng cách Euclide bình phương 2D chính xác (Felzenszwalb & Huttenlocher 2012).
#[allow(clippy::cast_precision_loss)]
fn edt_2d_sq(seed: &[bool], w: usize, h: usize) -> Vec<f32> {
    const INF: f32 = 1e20;
    let mut f = vec![INF; w * h];
    for (dst, &inside) in f.iter_mut().zip(seed.iter()) {
        if inside {
            *dst = 0.0;
        }
    }
    let side = w.max(h);
    let mut v = vec![0usize; side];
    let mut z = vec![0.0f32; side + 1];
    let mut line = vec![0.0f32; side];
    let mut out = vec![0.0f32; side];

    // Theo từng cột
    for x in 0..w {
        for y in 0..h {
            line[y] = f[y * w + x];
        }
        edt_1d(&line[..h], &mut out[..h], &mut v[..h], &mut z[..=h]);
        for y in 0..h {
            f[y * w + x] = out[y];
        }
    }
    // Theo từng hàng
    for y in 0..h {
        let row = &mut f[y * w..(y + 1) * w];
        edt_1d(row, &mut out[..w], &mut v[..w], &mut z[..=w]);
        row.copy_from_slice(&out[..w]);
    }
    f
}

#[allow(clippy::cast_precision_loss)]
fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        let qf = q as f32;
        let fq = f[q];
        loop {
            let vk = v[k] as f32;
            let s = ((fq + qf * qf) - (f[v[k]] + vk * vk)) / (2.0 * (qf - vk));
            if s > z[k] {
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = f32::INFINITY;
                break;
            }
            if k == 0 {
                v[0] = q;
                z[0] = f32::NEG_INFINITY;
                z[1] = f32::INFINITY;
                break;
            }
            k -= 1;
        }
    }
    k = 0;
    for (q, dst) in d.iter_mut().enumerate() {
        let qf = q as f32;
        while z[k + 1] < qf {
            k += 1;
        }
        let diff = qf - v[k] as f32;
        *dst = diff * diff + f[v[k]];
    }
}

// ───────────────────── Canny (σ = 1,4; phân vị 80/95 %) ─────────────────────

#[allow(clippy::cast_precision_loss)]
fn gaussian_kernel_1d() -> [f32; CANNY_RADIUS + 1] {
    let mut k = [0.0f32; CANNY_RADIUS + 1];
    let denom = 2.0 * CANNY_SIGMA * CANNY_SIGMA;
    let mut sum = 0.0f32;
    for (i, slot) in k.iter_mut().enumerate() {
        let x = i as f32;
        let val = (-(x * x) / denom).exp();
        *slot = val;
        sum += if i == 0 { val } else { 2.0 * val };
    }
    for slot in &mut k {
        *slot /= sum;
    }
    k
}

fn gaussian_blur_separable(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let k = gaussian_kernel_1d();
    let [k0, k1, k2, k3, k4] = k;
    let mut tmp = vec![0.0f32; w * h];
    let mut dst = vec![0.0f32; w * h];

    // Quét ngang
    for y in 0..h {
        let s = &src[y * w..(y + 1) * w];
        let t = &mut tmp[y * w..(y + 1) * w];
        let left_end = CANNY_RADIUS.min(w);
        for x in 0..left_end {
            let mut acc = s[x] * k0;
            for (r, &kr) in k.iter().enumerate().skip(1) {
                let lo = x.saturating_sub(r);
                let hi = (x + r).min(w - 1);
                acc += (s[lo] + s[hi]) * kr;
            }
            t[x] = acc;
        }
        if w > 2 * CANNY_RADIUS {
            for x in CANNY_RADIUS..(w - CANNY_RADIUS) {
                t[x] = s[x] * k0
                    + (s[x - 1] + s[x + 1]) * k1
                    + (s[x - 2] + s[x + 2]) * k2
                    + (s[x - 3] + s[x + 3]) * k3
                    + (s[x - 4] + s[x + 4]) * k4;
            }
            for x in (w - CANNY_RADIUS)..w {
                let mut acc = s[x] * k0;
                for (r, &kr) in k.iter().enumerate().skip(1) {
                    let lo = x.saturating_sub(r);
                    let hi = (x + r).min(w - 1);
                    acc += (s[lo] + s[hi]) * kr;
                }
                t[x] = acc;
            }
        }
    }

    // Quét dọc theo hàng để thân thiện bộ nhớ đệm
    for y in 0..h {
        let out = &mut dst[y * w..(y + 1) * w];
        if y >= CANNY_RADIUS && y + CANNY_RADIUS < h {
            let r0 = &tmp[y * w..(y + 1) * w];
            let rm1 = &tmp[(y - 1) * w..y * w];
            let rp1 = &tmp[(y + 1) * w..(y + 2) * w];
            let rm2 = &tmp[(y - 2) * w..(y - 1) * w];
            let rp2 = &tmp[(y + 2) * w..(y + 3) * w];
            let rm3 = &tmp[(y - 3) * w..(y - 2) * w];
            let rp3 = &tmp[(y + 3) * w..(y + 4) * w];
            let rm4 = &tmp[(y - 4) * w..(y - 3) * w];
            let rp4 = &tmp[(y + 4) * w..(y + 5) * w];
            for x in 0..w {
                out[x] = r0[x] * k0
                    + (rm1[x] + rp1[x]) * k1
                    + (rm2[x] + rp2[x]) * k2
                    + (rm3[x] + rp3[x]) * k3
                    + (rm4[x] + rp4[x]) * k4;
            }
        } else {
            for x in 0..w {
                let mut acc = tmp[y * w + x] * k0;
                for (r, &kr) in k.iter().enumerate().skip(1) {
                    let lo = y.saturating_sub(r);
                    let hi = (y + r).min(h - 1);
                    acc += (tmp[lo * w + x] + tmp[hi * w + x]) * kr;
                }
                out[x] = acc;
            }
        }
    }
    dst
}

struct CannyResult {
    edges: Vec<u8>,
    /// Góc pháp tuyến cạnh lượng tử về `[0, HOUGH_THETA_BINS)` (bước 0,5°).
    theta_bin: Vec<u16>,
    points: Vec<(u32, u32)>,
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn sobel_and_thresholds(
    blurred: &[f32],
    w: usize,
    h: usize,
    excl: &[f32],
) -> Option<(Vec<f32>, Vec<u16>, f32, f32)> {
    let n = w * h;
    let mut mag = vec![0.0f32; n];
    let mut theta_bin = vec![0u16; n];
    let mut hist = [0u32; CANNY_HIST_BINS];
    let mut bg_count = 0u64;
    let has_excl = !excl.is_empty();
    let bin_scale = (CANNY_HIST_BINS - 1) as f32;
    let angle_scale = HOUGH_THETA_BINS as f32 / std::f32::consts::PI;

    for y in 1..(h - 1) {
        let r0 = &blurred[(y - 1) * w..y * w];
        let r1 = &blurred[y * w..(y + 1) * w];
        let r2 = &blurred[(y + 1) * w..(y + 2) * w];
        let row = y * w;
        for x in 1..(w - 1) {
            let dx = ((r0[x + 1] + 2.0 * r1[x + 1] + r2[x + 1])
                - (r0[x - 1] + 2.0 * r1[x - 1] + r2[x - 1]))
                * 0.125;
            let dy = ((r2[x - 1] + 2.0 * r2[x] + r2[x + 1])
                - (r0[x - 1] + 2.0 * r0[x] + r0[x + 1]))
                * 0.125;
            let m = (dx * dx + dy * dy).sqrt();
            let idx = row + x;
            mag[idx] = m;
            if m >= CANNY_HIGH_FLOOR * 0.25 {
                let mut ang = dy.atan2(dx);
                if ang < 0.0 {
                    ang += std::f32::consts::PI;
                }
                let b = (ang * angle_scale).round() as usize;
                theta_bin[idx] = (b % HOUGH_THETA_BINS) as u16;
            }
            if !has_excl || excl[idx] < 0.5 {
                let bin = ((m * bin_scale) as usize).min(CANNY_HIST_BINS - 1);
                hist[bin] += 1;
                bg_count += 1;
            }
        }
    }

    if bg_count == 0 {
        return None;
    }

    let quantile = |q: f64| -> f32 {
        let target = (bg_count as f64 * q).ceil() as u64;
        let mut acc = 0u64;
        for (i, &c) in hist.iter().enumerate() {
            acc += u64::from(c);
            if acc >= target {
                return i as f32 / bin_scale;
            }
        }
        1.0
    };
    let p80 = quantile(0.80);
    let p95 = quantile(0.95);
    let t_high = p95.max(CANNY_HIGH_FLOOR);
    let t_low = p80.max(0.4 * t_high).min(t_high);
    Some((mag, theta_bin, t_low, t_high))
}

#[allow(clippy::cast_possible_truncation)]
fn canny_edges(blurred: &[f32], w: usize, h: usize, excl: &[f32]) -> CannyResult {
    let n = w * h;
    let Some((mag, theta_bin, t_low, t_high)) = sobel_and_thresholds(blurred, w, h, excl) else {
        return CannyResult {
            edges: vec![0; n],
            theta_bin: vec![0; n],
            points: Vec::new(),
        };
    };

    let has_excl = !excl.is_empty();
    let mut state = vec![0u8; n];
    let mut stack = Vec::new();
    for y in 1..(h - 1) {
        let row = y * w;
        for x in 1..(w - 1) {
            let idx = row + x;
            let m = mag[idx];
            if m < t_low || (has_excl && excl[idx] >= 0.5) {
                continue;
            }
            // 360 bin ứng với [0°, 180°): 0° = [0..45) ∪ [315..360), 45° = [45..135),
            // 90° = [135..225), 135° = [225..315).
            let b = theta_bin[idx];
            let (m1, m2) = if !(45..315).contains(&b) {
                (mag[idx - 1], mag[idx + 1])
            } else if b < 135 {
                (mag[idx - w - 1], mag[idx + w + 1])
            } else if b < 225 {
                (mag[idx - w], mag[idx + w])
            } else {
                (mag[idx - w + 1], mag[idx + w - 1])
            };
            if m >= m1 && m > m2 {
                if m >= t_high {
                    state[idx] = 2;
                    stack.push(idx);
                } else {
                    state[idx] = 1;
                }
            }
        }
    }

    while let Some(idx) = stack.pop() {
        let x = idx % w;
        let y = idx / w;
        for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            let nrow = ny * w;
            for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let nidx = nrow + nx;
                if state[nidx] == 1 {
                    state[nidx] = 2;
                    stack.push(nidx);
                }
            }
        }
    }

    let mut edges = vec![0u8; n];
    let mut points = Vec::new();
    for y in 1..(h - 1) {
        let row = y * w;
        for x in 1..(w - 1) {
            let idx = row + x;
            if state[idx] == 2 {
                edges[idx] = 1;
                points.push((x as u32, y as u32));
            }
        }
    }
    CannyResult {
        edges,
        theta_bin,
        points,
    }
}

// ───────────────────── Hough xác suất (Matas et al. 2000) ─────────────────────

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn probabilistic_hough(canny: &CannyResult, w: usize, h: usize, min_len_px: f64) -> Vec<[V2; 2]> {
    let mut cos_tab = [0.0f32; HOUGH_THETA_BINS];
    let mut sin_tab = [0.0f32; HOUGH_THETA_BINS];
    for t in 0..HOUGH_THETA_BINS {
        let ang = (t as f64) * PI / (HOUGH_THETA_BINS as f64);
        cos_tab[t] = ang.cos() as f32;
        sin_tab[t] = ang.sin() as f32;
    }

    let rho_max = ((w as f64).hypot(h as f64).ceil() as i32).max(1);
    let num_rho = (2 * rho_max + 1) as usize;
    let mut acc = vec![0u16; HOUGH_THETA_BINS * num_rho];

    let mut active = canny.edges.clone();
    let mut voted = vec![0u8; w * h];
    let mut points = canny.points.clone();
    let mut rng = SplitMix64(0x5205_4C49_4E45_5301);
    for i in (1..points.len()).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        points.swap(i, j);
    }

    let vote_thresh = (min_len_px * 0.30).clamp(10.0, 25.0) as u16;
    let mut segments = Vec::new();
    let mut trace_buf = Vec::with_capacity(512);

    for &(px, py) in &points {
        let idx = (py as usize) * w + (px as usize);
        if active[idx] == 0 {
            continue;
        }
        let center_t = i32::from(canny.theta_bin[idx]);
        let xf = px as f32;
        let yf = py as f32;
        let mut best_count = 0u16;
        let mut best_t = 0usize;
        for dt in -HOUGH_ANGLE_HALF_BINS..=HOUGH_ANGLE_HALF_BINS {
            let t = (center_t + dt).rem_euclid(HOUGH_THETA_BINS as i32) as usize;
            let r = (xf * cos_tab[t] + yf * sin_tab[t]).round() as i32 + rho_max;
            let cell = &mut acc[t * num_rho + (r as usize)];
            *cell = cell.saturating_add(1);
            if *cell > best_count {
                best_count = *cell;
                best_t = t;
            }
        }
        voted[idx] = 1;

        if best_count < vote_thresh
            || (best_count > vote_thresh && !(best_count - vote_thresh).is_multiple_of(4))
        {
            continue;
        }

        let dir0 = V2::new(-f64::from(sin_tab[best_t]), f64::from(cos_tab[best_t]));
        let origin = V2::new(f64::from(px), f64::from(py));
        if let Some(seg) = extract_hough_segment(
            origin,
            dir0,
            &active,
            &canny.theta_bin,
            w,
            h,
            min_len_px,
            &mut trace_buf,
        ) {
            segments.push(seg);
            for &(cx, cy) in &trace_buf {
                let cidx = (cy as usize) * w + (cx as usize);
                if active[cidx] == 0 {
                    continue;
                }
                active[cidx] = 0;
                if voted[cidx] != 0 {
                    unvote_pixel(
                        cx,
                        cy,
                        i32::from(canny.theta_bin[cidx]),
                        &cos_tab,
                        &sin_tab,
                        rho_max,
                        num_rho,
                        &mut acc,
                    );
                    voted[cidx] = 0;
                }
            }
        }
    }
    segments
}

#[allow(clippy::too_many_arguments)]
fn extract_hough_segment(
    origin: V2,
    dir0: V2,
    active: &[u8],
    theta_bin: &[u16],
    w: usize,
    h: usize,
    min_len_px: f64,
    trace_buf: &mut Vec<(u32, u32)>,
) -> Option<[V2; 2]> {
    trace_line_pixels(origin, dir0, active, theta_bin, w, h, trace_buf);
    if trace_buf.len() < 8 {
        return None;
    }
    // Khớp TLS sơ bộ rồi dò lại 1 lượt để không bị đứt đoạn dài do lượng tử góc 0,5°.
    let (mean, dir_ref) = fit_tls_pixels(trace_buf);
    trace_line_pixels(mean, dir_ref, active, theta_bin, w, h, trace_buf);
    if trace_buf.len() < 8 {
        return None;
    }
    let (mean, dir) = fit_tls_pixels(trace_buf);
    let (mut t_min, mut t_max) = (f64::INFINITY, f64::NEG_INFINITY);
    for &(cx, cy) in trace_buf.iter() {
        let s = (V2::new(f64::from(cx), f64::from(cy)) - mean).dot(dir);
        t_min = t_min.min(s);
        t_max = t_max.max(s);
    }
    if t_max - t_min < min_len_px {
        return None;
    }
    Some(canonical_seg(mean + dir * t_min, mean + dir * t_max))
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_arguments
)]
fn unvote_pixel(
    px: u32,
    py: u32,
    center_t: i32,
    cos_tab: &[f32; HOUGH_THETA_BINS],
    sin_tab: &[f32; HOUGH_THETA_BINS],
    rho_max: i32,
    num_rho: usize,
    acc: &mut [u16],
) {
    let xf = px as f32;
    let yf = py as f32;
    for dt in -HOUGH_ANGLE_HALF_BINS..=HOUGH_ANGLE_HALF_BINS {
        let t = (center_t + dt).rem_euclid(HOUGH_THETA_BINS as i32) as usize;
        let r = (xf * cos_tab[t] + yf * sin_tab[t]).round() as i32 + rho_max;
        let cell = &mut acc[t * num_rho + (r as usize)];
        *cell = cell.saturating_sub(1);
    }
}

/// Dò hai chiều dọc theo đường `(origin, dir)` qua ảnh cạnh, cho phép khe ≤ 3 px.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_arguments
)]
fn trace_line_pixels(
    origin: V2,
    dir: V2,
    active: &[u8],
    theta_bin: &[u16],
    w: usize,
    h: usize,
    out: &mut Vec<(u32, u32)>,
) {
    // Sai lệch góc pháp tuyến ≤ 15° = 30 bin (bước 0,5°).
    const BIN_TOL: i32 = 30;
    out.clear();
    let normal = V2::new(-dir.y, dir.x);
    let mut n_ang = normal.y.atan2(normal.x);
    if n_ang < 0.0 {
        n_ang += PI;
    }
    let normal_bin = ((n_ang * (HOUGH_THETA_BINS as f64) / PI).round() as i32)
        .rem_euclid(HOUGH_THETA_BINS as i32);
    let wi = w as i32;
    let hi = h as i32;
    let max_steps = (w + h) as i32;

    let check_step = |p: V2, dst: &mut Vec<(u32, u32)>| -> bool {
        let rx = p.x.round() as i32;
        let ry = p.y.round() as i32;
        if rx < 0 || rx >= wi || ry < 0 || ry >= hi {
            return false;
        }
        let mut found = false;
        for dy in -1..=1 {
            let ny = ry + dy;
            if ny < 0 || ny >= hi {
                continue;
            }
            for dx in -1..=1 {
                let nx = rx + dx;
                if nx < 0 || nx >= wi {
                    continue;
                }
                let idx = (ny as usize) * w + (nx as usize);
                if active[idx] == 0 {
                    continue;
                }
                let q = V2::new(f64::from(nx), f64::from(ny));
                if (q - origin).dot(normal).abs() > 1.25 {
                    continue;
                }
                let diff = (i32::from(theta_bin[idx]) - normal_bin).abs();
                let cyclic = diff.min(HOUGH_THETA_BINS as i32 - diff);
                if cyclic <= BIN_TOL {
                    dst.push((nx as u32, ny as u32));
                    found = true;
                }
            }
        }
        found
    };

    // Bước 0 ở giữa, sau đó đi theo +dir và -dir.
    let _ = check_step(origin, out);
    for sign in [1.0, -1.0] {
        let mut gap = 0i32;
        for step in 1..=max_steps {
            let p = origin + dir * (sign * f64::from(step));
            if p.x < -1.0 || p.y < -1.0 || p.x > w as f64 || p.y > h as f64 {
                break;
            }
            if check_step(p, out) {
                gap = 0;
            } else {
                gap += 1;
                if gap > HOUGH_MAX_GAP {
                    break;
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
}

#[allow(clippy::cast_precision_loss)]
fn fit_tls_pixels(pts: &[(u32, u32)]) -> (V2, V2) {
    let n = pts.len() as f64;
    let mut mean = V2::default();
    for &(x, y) in pts {
        mean = mean + V2::new(f64::from(x), f64::from(y));
    }
    mean = mean * (1.0 / n);
    let (mut cxx, mut cxy, mut cyy) = (0.0, 0.0, 0.0);
    for &(x, y) in pts {
        let dx = f64::from(x) - mean.x;
        let dy = f64::from(y) - mean.y;
        cxx += dx * dx;
        cxy += dx * dy;
        cyy += dy * dy;
    }
    let theta = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
    (mean, V2::new(theta.cos(), theta.sin()))
}

// ───────────────────── Gộp đoạn cộng tuyến (Δθ ≤ 1°, dist ≤ 2 px) ─────────────────────

fn canonical_seg(a: V2, b: V2) -> [V2; 2] {
    if a.x
        .total_cmp(&b.x)
        .then_with(|| a.y.total_cmp(&b.y))
        .is_le()
    {
        [a, b]
    } else {
        [b, a]
    }
}

fn merge_collinear(
    mut segs: Vec<[V2; 2]>,
    excl: &[f32],
    w: usize,
    h: usize,
    min_len_px: f64,
) -> Vec<[V2; 2]> {
    let mut changed = true;
    while changed {
        changed = false;
        let mut i = 0;
        while i < segs.len() {
            let mut j = i + 1;
            while j < segs.len() {
                if let Some(merged) = try_merge_pair(segs[i], segs[j], excl, w, h) {
                    segs[i] = merged;
                    segs.swap_remove(j);
                    changed = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
    }
    segs.retain(|&[a, b]| (b - a).norm() >= min_len_px);
    segs.sort_by(|x, y| {
        x[0].x
            .total_cmp(&y[0].x)
            .then_with(|| x[0].y.total_cmp(&y[0].y))
            .then_with(|| x[1].x.total_cmp(&y[1].x))
            .then_with(|| x[1].y.total_cmp(&y[1].y))
    });
    segs
}

fn try_merge_pair(s1: [V2; 2], s2: [V2; 2], excl: &[f32], w: usize, h: usize) -> Option<[V2; 2]> {
    let d1 = s1[1] - s1[0];
    let d2 = s2[1] - s2[0];
    let l1 = d1.norm();
    let l2 = d2.norm();
    if l1 <= 1e-6 || l2 <= 1e-6 {
        return None;
    }
    let u1 = d1 * (1.0 / l1);
    let mut u2 = d2 * (1.0 / l2);
    let dot = u1.dot(u2);
    if dot.abs() < MERGE_COS_MIN {
        return None;
    }
    if dot < 0.0 {
        u2 = u2 * -1.0;
    }
    // Hướng và tâm trọng số theo độ dài.
    let dir_raw = u1 * l1 + u2 * l2;
    let dir = dir_raw * (1.0 / dir_raw.norm());
    let normal = V2::new(-dir.y, dir.x);
    let m1 = (s1[0] + s1[1]) * 0.5;
    let m2 = (s2[0] + s2[1]) * 0.5;
    let origin = (m1 * l1 + m2 * l2) * (1.0 / (l1 + l2));

    let pts = [s1[0], s1[1], s2[0], s2[1]];
    if pts
        .iter()
        .any(|&p| (p - origin).dot(normal).abs() > MERGE_DIST_MAX)
    {
        return None;
    }

    let (p1a, p1b) = ((s1[0] - origin).dot(dir), (s1[1] - origin).dot(dir));
    let (lo1, hi1) = (p1a.min(p1b), p1a.max(p1b));
    let (p2a, p2b) = ((s2[0] - origin).dot(dir), (s2[1] - origin).dot(dir));
    let (lo2, hi2) = (p2a.min(p2b), p2a.max(p2b));

    let (gap, gap_lo, gap_hi) = if hi1 < lo2 {
        (lo2 - hi1, hi1, lo2)
    } else if hi2 < lo1 {
        (lo1 - hi2, hi2, lo1)
    } else {
        (0.0, 0.0, 0.0)
    };
    if gap > MERGE_GAP_MAX {
        return None;
    }
    // Không gộp hai đoạn nằm hai bên vùng người đã loại.
    if gap > 0.0 && !excl.is_empty() && gap_crosses_person(origin, dir, gap_lo, gap_hi, excl, w, h)
    {
        return None;
    }

    let t_min = lo1.min(lo2);
    let t_max = hi1.max(hi2);
    Some(canonical_seg(origin + dir * t_min, origin + dir * t_max))
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn gap_crosses_person(
    origin: V2,
    dir: V2,
    t0: f64,
    t1: f64,
    excl: &[f32],
    w: usize,
    h: usize,
) -> bool {
    let steps = ((t1 - t0).ceil() as usize).max(1);
    for k in 0..=steps {
        let t = t0 + (t1 - t0) * (k as f64 / steps as f64);
        let p = origin + dir * t;
        let x = p.x.round();
        let y = p.y.round();
        if x >= 0.0
            && y >= 0.0
            && (x as usize) < w
            && (y as usize) < h
            && excl[(y as usize) * w + (x as usize)] >= 0.5
        {
            return true;
        }
    }
    false
}
