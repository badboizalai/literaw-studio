//! Phát hiện đa tỉ lệ P1/P2/P3 và ghép tile (SPEC-M03 REQ-M03-03, plan §2.3).
#![forbid(unsafe_code)]

use tokio_util::sync::CancellationToken;

use super::{
    Affine2, AnalysisSource, AnalysisSpace, DetTile, Detection, FaceDetector, FaceError, PointN,
    RectN, weighted_nms,
};

/// Cạnh dài khung P1/P2 (`L_A`) và P3.
const COARSE_EDGE: u32 = 2048;
const FINE_EDGE: u32 = 4096;
const TILE: u32 = 512;
/// Chồng lấn 25%.
const STRIDE: u32 = 384;
const NMS_IOU: f32 = 0.3;
/// Hộp cách biên ô dưới 4 px (trên ô 512) coi như bị cắt; tính theo tỉ lệ cạnh ô.
const CUT_MARGIN: f32 = 4.0 / 512.0;

/// Ô chữ nhật trong khung đã thu nhỏ, px.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Cách đặt một ô vào đầu vào vuông của model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Letterbox {
    /// Kích thước phần ảnh, px đầu vào; phần còn lại là lề đen.
    pub content: [u32; 2],
    /// Lề trái, lề trên.
    pub pad: [u32; 2],
    /// Px đầu vào (kể cả lề) → analysis chuẩn hóa.
    pub to_analysis: Affine2,
}

/// Đặt ô `tile` của khung `frame` vào giữa đầu vào `input`², tỉ lệ `input / side`.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // tọa độ chuẩn hóa, f64 → f32
pub fn letterbox(tile: &TileRect, side: u32, frame: [u32; 2], input: u32) -> Letterbox {
    let content = [tile.w, tile.h].map(|n| ((n * input + side / 2) / side).clamp(1, input));
    let pad = content.map(|n| (input - n) / 2);
    let axis = |i: usize, start: u32, len: u32| {
        let frame = f64::from(frame[i]);
        let step = f64::from(len) / f64::from(content[i]) / frame;
        let origin = f64::from(start) / frame - f64::from(pad[i]) * step;
        (step as f32, origin as f32)
    };
    let (sx, ox) = axis(0, tile.x, tile.w);
    let (sy, oy) = axis(1, tile.y, tile.h);
    Letterbox {
        content,
        pad,
        to_analysis: Affine2 {
            m: [[sx, 0.0, ox], [0.0, sy, oy]],
        },
    }
}

/// Lưới ô 512 px bước 384 phủ kín khung; ô cuối lùi về sát biên. Cạnh khung < 512 thì ô ngắn lại.
#[must_use]
pub fn tile_grid([w, h]: [u32; 2]) -> Vec<TileRect> {
    let starts = |len: u32| {
        let last = len.saturating_sub(TILE);
        (0..last)
            .step_by(STRIDE as usize)
            .chain(std::iter::once(last))
    };
    starts(h)
        .flat_map(|y| starts(w).map(move |x| (x, y)))
        .map(|(x, y)| TileRect {
            x,
            y,
            w: w.min(TILE),
            h: h.min(TILE),
        })
        .collect()
}

/// Hộp nằm trọn trong ô: cách mọi biên ô ít nhất [`CUT_MARGIN`], trừ biên trùng biên ảnh.
fn is_whole(b: &RectN, tile: &DetTile<'_>, input: f32) -> bool {
    let [[sx, _, ox], [_, sy, oy]] = tile.to_analysis.m;
    let (x0, y0) = ((b.x - ox) / (sx * input), (b.y - oy) / (sy * input));
    let (x1, y1) = (x0 + b.w / (sx * input), y0 + b.h / (sy * input));
    [x0, y0, 1.0 - x1, 1.0 - y1]
        .iter()
        .zip(tile.touches_image_edge)
        .all(|(&gap, image_edge)| image_edge || gap >= CUT_MARGIN)
}

/// Bỏ hộp bị biên ô cắt khi có ô khác của cùng lượt chứa trọn nó; không có thì giữ (REQ-M03-03).
/// `per_tile[i]` là các hộp (analysis chuẩn hóa) của `tiles[i]`.
#[allow(clippy::cast_precision_loss)] // cạnh đầu vào model: 128 hoặc 192
pub(super) fn drop_cut(
    per_tile: Vec<Vec<Detection>>,
    tiles: &[DetTile<'_>],
    input: u32,
) -> Vec<Detection> {
    let input = input as f32;
    per_tile
        .into_iter()
        .zip(tiles)
        .flat_map(|(dets, own)| dets.into_iter().map(move |d| (d, own)))
        .filter(|(d, own)| {
            is_whole(&d.bbox, own, input) || !tiles.iter().any(|t| is_whole(&d.bbox, t, input))
        })
        .map(|(d, _)| d)
        .collect()
}

/// Ánh xạ hộp + keypoint từ đầu vào chuẩn hóa của một ô về analysis; `m` không xoay.
pub(super) fn to_analysis(d: &Detection, m: &Affine2, input: f32) -> Detection {
    let point = |x: f32, y: f32| {
        m.apply(PointN {
            x: x * input,
            y: y * input,
        })
    };
    let corner = point(d.bbox.x, d.bbox.y);
    let mut out = *d;
    out.bbox = RectN {
        x: corner.x,
        y: corner.y,
        w: d.bbox.w * input * m.m[0][0],
        h: d.bbox.h * input * m.m[1][1],
    };
    out.keypoints.0 = d.keypoints.0.map(|k| point(k.x, k.y));
    out
}

/// Lấy mẫu một ô: RGB8 `input`², lề đen.
fn render(
    src: &dyn AnalysisSource,
    lb: &Letterbox,
    input: u32,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, FaceError> {
    let [w, h] = lb.content;
    let pad = lb.pad.map(|n| n as usize);
    #[allow(clippy::cast_precision_loss)] // lề < cạnh đầu vào model
    let origin = lb.to_analysis.apply(PointN {
        x: lb.pad[0] as f32,
        y: lb.pad[1] as f32,
    });
    let mut m = lb.to_analysis;
    m.m[0][2] = origin.x;
    m.m[1][2] = origin.y;
    let rgb = src.sample_affine(&m, w, h, cancel)?;
    let (row, stride) = (w as usize * 3, input as usize * 3);
    if rgb.len() != row * h as usize {
        return Err(FaceError::Source("crop size mismatch".into()));
    }
    let mut out = vec![0; stride * input as usize];
    for (to, from) in out
        .chunks_exact_mut(stride)
        .skip(pad[1])
        .zip(rgb.chunks_exact(row))
    {
        to[pad[0] * 3..][..row].copy_from_slice(from);
    }
    Ok(out)
}

/// Khung O thu về cạnh dài tối đa `long_edge`; cùng cách làm tròn với `AnalysisSource`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // ≤ long_edge
fn frame_size(space: &AnalysisSpace, long_edge: u32) -> [u32; 2] {
    let full = [space.width_px_full, space.height_px_full];
    let long = full[0].max(full[1]);
    let k = f64::from(long_edge.min(long)) / f64::from(long);
    full.map(|n| ((f64::from(n) * k).round() as u32).max(1))
}

/// P1 toàn khung + P2 lưới ô trên khung 2048; P3 lưới ô trên khung 4096 khi bật "Ảnh nhóm" hoặc
/// P1+P2 không thấy mặt nào (REQ-M03-03, REQ-M03-14). Hộp chuẩn hóa theo `space`, giảm dần theo
/// score.
///
/// Ô được lấy thẳng từ pyramid qua `sample_affine`, không dựng ảnh 4096.
///
/// # Errors
/// [`FaceError::Cancelled`], lỗi của `src` hoặc của `detector`.
pub fn detect_multiscale(
    src: &dyn AnalysisSource,
    space: &AnalysisSpace,
    detector: &dyn FaceDetector,
    group_mode: bool,
    cancel: &CancellationToken,
) -> Result<Vec<Detection>, FaceError> {
    let input = detector.input_size();
    let pass = |rects: &[TileRect], side: u32, frame: [u32; 2]| {
        let mut pixels = Vec::with_capacity(rects.len());
        for rect in rects {
            let lb = letterbox(rect, side, frame, input);
            pixels.push((render(src, &lb, input, cancel)?, lb.to_analysis));
        }
        let tiles: Vec<_> = rects
            .iter()
            .zip(&pixels)
            .map(|(r, (rgb8, to_analysis))| DetTile {
                rgb8,
                to_analysis: *to_analysis,
                touches_image_edge: [
                    r.x == 0,
                    r.y == 0,
                    r.x + r.w == frame[0],
                    r.y + r.h == frame[1],
                ],
            })
            .collect();
        detector.detect(&tiles, cancel)
    };

    let coarse = frame_size(space, COARSE_EDGE);
    let [w, h] = coarse;
    let whole = TileRect { x: 0, y: 0, w, h };
    // P1 chạy riêng: ô toàn khung chứa trọn mọi hộp nên sẽ làm P2 mất hết hộp chạm biên.
    let mut found = pass(&[whole], w.max(h), coarse)?;
    found.extend(pass(&tile_grid(coarse), TILE, coarse)?);
    let fine = frame_size(space, FINE_EDGE);
    if fine != coarse && (group_mode || found.is_empty()) {
        found.extend(pass(&tile_grid(fine), TILE, fine)?);
    }
    Ok(weighted_nms(found, NMS_IOU))
}
