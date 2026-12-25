//! MediaPipe Selfie Segmenter 2 lớp (cấp Reduced — SPEC-M04 REQ-M04-09, plan §2.2 & §2.9).
#![forbid(unsafe_code)]

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::{ParseError, PersonSegmenter};
use crate::{
    runtime::{AiError, LockEntry, TensorOwned, TensorView},
    service::{InferRequest, InferenceService, Priority},
};

/// Cạnh đầu vào cố định của `mediapipe-selfie-segmenter` bản vuông (plan §2.9).
pub const SEGMENTER_INPUT_SIZE: u32 = 256;
const PIXEL_COUNT: usize = (SEGMENTER_INPUT_SIZE as usize) * (SEGMENTER_INPUT_SIZE as usize);

/// Adapter cho `mediapipe-selfie-segmenter` (2 lớp: background/person), đầu vào 256² chuẩn hóa `[0, 1]`.
pub struct SelfieSegmenter {
    service: Arc<InferenceService>,
    input: String,
    output: String,
    priority: Priority,
}

impl SelfieSegmenter {
    pub const MODEL_ID: &'static str = "mediapipe-selfie-segmenter";

    /// Đọc tên tensor từ `io` của `entry` trong `models.lock.json`.
    ///
    /// # Errors
    /// [`ParseError::Ai`] (`AiError::Lock`) khi `io` thiếu hoặc không đúng shape 256² của Segmenter.
    pub fn new(
        service: Arc<InferenceService>,
        entry: &LockEntry,
        priority: Priority,
    ) -> Result<Self, ParseError> {
        let bad = || AiError::Lock(format!("{}: unexpected io", entry.id));
        let io = entry.io.as_ref().ok_or_else(bad)?;
        let ([input], [output]) = (&io.inputs[..], &io.outputs[..]) else {
            return Err(bad().into());
        };
        let s = i64::from(SEGMENTER_INPUT_SIZE);
        let output_ok = output.shape == [1, s, s, 1] || output.shape == [1, s, s];
        if input.shape != [1, s, s, 3] || !output_ok {
            return Err(bad().into());
        }
        Ok(Self {
            service,
            input: input.name.clone(),
            output: output.name.clone(),
            priority,
        })
    }
}

fn find_output<'a>(
    outputs: &'a [TensorOwned],
    name: &str,
    len: usize,
) -> Result<&'a [f32], AiError> {
    outputs
        .iter()
        .find(|t| t.name == name && t.data.len() == len)
        .map(|t| &t.data[..])
        .ok_or_else(|| AiError::Runtime(format!("bad output {name}")))
}

/// Co giãn song tuyến ảnh RGB8 `(w × h)` về `256 × 256` chuẩn hóa `[0, 1]` (NHWC).
///
/// # Errors
/// [`ParseError::Ai`] khi kích thước bằng 0 hoặc độ dài buffer không khớp `w * h * 3`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // chỉ số pixel trong phạm vi w, h ≤ 8192
pub fn resize_rgb8_stretch_256(rgb8: &[u8], w: u32, h: u32) -> Result<Vec<f32>, ParseError> {
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(3))
        .ok_or_else(|| AiError::Runtime("segmenter image size overflow".into()))?;
    if w == 0 || h == 0 || rgb8.len() != expected {
        return Err(AiError::Runtime("segmenter invalid rgb8 dimensions".into()).into());
    }

    if w == SEGMENTER_INPUT_SIZE && h == SEGMENTER_INPUT_SIZE {
        return Ok(rgb8.iter().map(|&v| f32::from(v) / 255.0).collect());
    }

    let mut out = vec![0.0f32; PIXEL_COUNT * 3];
    let dst_s = SEGMENTER_INPUT_SIZE as f32;
    let width_f = w as f32;
    let height_f = h as f32;
    let max_x = w - 1;
    let max_y = h - 1;
    let inv_255 = 1.0 / 255.0;

    for dy in 0..SEGMENTER_INPUT_SIZE {
        let sy = ((dy as f32 + 0.5) * height_f / dst_s - 0.5).clamp(0.0, max_y as f32);
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(max_y);
        let fy = sy - y0 as f32;
        let wy0 = 1.0 - fy;

        for dx in 0..SEGMENTER_INPUT_SIZE {
            let sx = ((dx as f32 + 0.5) * width_f / dst_s - 0.5).clamp(0.0, max_x as f32);
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(max_x);
            let fx = sx - x0 as f32;
            let wx0 = 1.0 - fx;

            let i00 = ((y0 * w + x0) as usize) * 3;
            let i10 = ((y0 * w + x1) as usize) * 3;
            let i01 = ((y1 * w + x0) as usize) * 3;
            let i11 = ((y1 * w + x1) as usize) * 3;
            let o = ((dy * SEGMENTER_INPUT_SIZE + dx) as usize) * 3;

            for c in 0..3 {
                let top = f32::from(rgb8[i00 + c]) * wx0 + f32::from(rgb8[i10 + c]) * fx;
                let bot = f32::from(rgb8[i01 + c]) * wx0 + f32::from(rgb8[i11 + c]) * fx;
                out[o + c] = (top * wy0 + bot * fy) * inv_255;
            }
        }
    }
    Ok(out)
}

/// Lấy mẫu song tuyến bản đồ xác suất `(src_w × src_h)` lên `(dst_w × dst_h)`, kẹp `[0, 1]`.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // tọa độ pixel trong phạm vi kích thước ảnh
pub fn upsample_prob_bilinear(
    prob: &[f32],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> Vec<f32> {
    let dst_len = (dst_w as usize).saturating_mul(dst_h as usize);
    if dst_len == 0
        || src_w == 0
        || src_h == 0
        || prob.len() != (src_w as usize).saturating_mul(src_h as usize)
    {
        return vec![0.0; dst_len];
    }
    if src_w == dst_w && src_h == dst_h {
        return prob
            .iter()
            .map(|&v| {
                if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
            .collect();
    }

    let mut out = vec![0.0f32; dst_len];
    let sw = src_w as f32;
    let sh = src_h as f32;
    let dw = dst_w as f32;
    let dh = dst_h as f32;
    let max_x = src_w - 1;
    let max_y = src_h - 1;

    for dy in 0..dst_h {
        let sy = ((dy as f32 + 0.5) * sh / dh - 0.5).clamp(0.0, max_y as f32);
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(max_y);
        let fy = sy - y0 as f32;
        let wy0 = 1.0 - fy;

        for dx in 0..dst_w {
            let sx = ((dx as f32 + 0.5) * sw / dw - 0.5).clamp(0.0, max_x as f32);
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(max_x);
            let fx = sx - x0 as f32;
            let wx0 = 1.0 - fx;

            let p00 = prob[(y0 * src_w + x0) as usize];
            let p10 = prob[(y0 * src_w + x1) as usize];
            let p01 = prob[(y1 * src_w + x0) as usize];
            let p11 = prob[(y1 * src_w + x1) as usize];
            let top = p00 * wx0 + p10 * fx;
            let bot = p01 * wx0 + p11 * fx;
            let val = top * wy0 + bot * fy;
            out[(dy * dst_w + dx) as usize] = if val.is_finite() {
                val.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }
    out
}

impl PersonSegmenter for SelfieSegmenter {
    fn model_id(&self) -> &'static str {
        Self::MODEL_ID
    }

    fn infer(
        &self,
        rgb8: &[u8],
        w: u32,
        h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        let data = resize_rgb8_stretch_256(rgb8, w, h)?;
        let s = i64::from(SEGMENTER_INPUT_SIZE);
        let result = self.service.infer(InferRequest {
            model_id: Self::MODEL_ID,
            inputs: vec![TensorView {
                name: &self.input,
                shape: &[1, s, s, 3],
                data: &data,
            }],
            priority: self.priority,
            coalesce_key: None,
            cancel: cancel.clone(),
        })?;
        let raw = find_output(&result.outputs, &self.output, PIXEL_COUNT)?;
        Ok(raw
            .iter()
            .map(|&v| {
                if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
            .collect())
    }
}
