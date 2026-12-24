//! Detector trên các ô đã letterbox (contract `face_types.rs`): BlazeFace short-range qua
//! `InferenceService` của M02.
#![forbid(unsafe_code)]

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::{
    Affine2, Detection, FaceError, PointN, decode_blazeface, multiscale, ssd_anchors_short_range,
};
use crate::{
    runtime::{AiError, LockEntry, TensorOwned, TensorView},
    service::{InferRequest, InferenceService, Priority},
};

/// Một ô RGB8 cạnh `input_size`, đã resize + letterbox.
pub struct DetTile<'a> {
    pub rgb8: &'a [u8],
    /// Px ô → analysis chuẩn hóa; chỉ co giãn + dịch.
    pub to_analysis: Affine2,
    /// Trái, trên, phải, dưới: cạnh ô trùng biên ảnh.
    pub touches_image_edge: [bool; 4],
}

pub trait FaceDetector: Send + Sync {
    fn model_id(&self) -> &'static str;
    fn input_size(&self) -> u32;

    /// `tiles` là toàn bộ ô của **một** lượt (P1, P2 hoặc P3). Trả hộp ở analysis chuẩn hóa, đã bỏ
    /// hộp bị biên ô cắt khi ô khác trong `tiles` chứa trọn; chưa NMS.
    ///
    /// # Errors
    /// [`FaceError::Cancelled`] (kiểm giữa các batch); [`FaceError::Ai`] khi model lỗi.
    fn detect(
        &self,
        tiles: &[DetTile<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<Detection>, FaceError>;
}

const INPUT: u32 = 128;
const ANCHORS: usize = 896;
const COORDS: usize = 16;
/// Số ô mỗi lần chạy khi model có batch động: tensor vào ≈ 3 MB, hủy vẫn kịp giữa hai batch.
const MAX_BATCH: usize = 16;

/// BlazeFace short-range, đầu vào 128² chuẩn hóa [−1, 1].
pub struct BlazeFaceShort {
    service: Arc<InferenceService>,
    input: String,
    regressors: String,
    scores: String,
    batch: usize,
    anchors: Vec<PointN>,
    priority: Priority,
    det_threshold: f32,
}

impl BlazeFaceShort {
    pub const MODEL_ID: &'static str = "mediapipe-face-detector-short";

    /// Đọc tên tensor và cờ batch động (chiều batch −1) từ `io` của `entry`.
    ///
    /// # Errors
    /// [`AiError::Lock`] khi `io` thiếu hoặc không đúng I/O của BlazeFace short-range.
    pub fn new(
        service: Arc<InferenceService>,
        entry: &LockEntry,
        priority: Priority,
        det_threshold: f32,
    ) -> Result<Self, FaceError> {
        let bad = || AiError::Lock(format!("{}: unexpected io", entry.id));
        let io = entry.io.as_ref().ok_or_else(bad)?;
        let [input] = &io.inputs[..] else {
            return Err(bad().into());
        };
        let batch = match input.shape[..] {
            [-1, 128, 128, 3] => MAX_BATCH,
            [1, 128, 128, 3] => 1,
            _ => return Err(bad().into()),
        };
        let output = |last: i64| {
            let found = io
                .outputs
                .iter()
                .find(|t| t.shape.get(1..) == Some(&[896, last]));
            found.map(|t| t.name.clone()).ok_or_else(bad)
        };
        Ok(Self {
            service,
            input: input.name.clone(),
            regressors: output(16)?,
            scores: output(1)?,
            batch,
            anchors: ssd_anchors_short_range(),
            priority,
            det_threshold,
        })
    }
}

/// Dữ liệu của output `name`, đúng `len` phần tử.
fn output<'a>(outputs: &'a [TensorOwned], name: &str, len: usize) -> Result<&'a [f32], AiError> {
    outputs
        .iter()
        .find(|t| t.name == name && t.data.len() == len)
        .map(|t| &t.data[..])
        .ok_or_else(|| AiError::Runtime(format!("bad output {name}")))
}

impl FaceDetector for BlazeFaceShort {
    fn model_id(&self) -> &'static str {
        Self::MODEL_ID
    }

    fn input_size(&self) -> u32 {
        INPUT
    }

    #[allow(clippy::cast_possible_wrap, clippy::cast_precision_loss)] // ≤ MAX_BATCH; 128
    fn detect(
        &self,
        tiles: &[DetTile<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<Detection>, FaceError> {
        let mut per_tile = Vec::with_capacity(tiles.len());
        for batch in tiles.chunks(self.batch) {
            let n = batch.len();
            let data: Vec<f32> = batch
                .iter()
                .flat_map(|t| t.rgb8)
                .map(|&v| (f32::from(v) - 127.5) / 127.5)
                .collect();
            // Không coalesce theo ô: người gọi hủy `cancel` của cả lượt phân tích cũ.
            let result = self.service.infer(InferRequest {
                model_id: Self::MODEL_ID,
                inputs: vec![TensorView {
                    name: &self.input,
                    shape: &[n as i64, 128, 128, 3],
                    data: &data,
                }],
                priority: self.priority,
                coalesce_key: None,
                cancel: cancel.clone(),
            })?;
            let reg = output(&result.outputs, &self.regressors, n * ANCHORS * COORDS)?;
            let scores = output(&result.outputs, &self.scores, n * ANCHORS)?;
            let rows = reg
                .chunks_exact(ANCHORS * COORDS)
                .zip(scores.chunks_exact(ANCHORS));
            per_tile.extend(batch.iter().zip(rows).map(|(tile, (reg, scores))| {
                decode_blazeface(reg, scores, &self.anchors, INPUT, self.det_threshold)
                    .iter()
                    .map(|d| multiscale::to_analysis(d, &tile.to_analysis, INPUT as f32))
                    .collect()
            }));
        }
        Ok(multiscale::drop_cut(per_tile, tiles, INPUT))
    }
}
