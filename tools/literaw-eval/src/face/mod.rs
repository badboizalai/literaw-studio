//! Harness chấm điểm eval khuôn mặt (SPEC-M03 REQ-M03-13, plan §5.3).
//!
//! Chạy offline: đọc nhãn + dự đoán (JSON nội bộ), ghép hộp bằng Hungarian, tính recall / NME theo
//! bucket IOD và nhóm Monk, bootstrap theo người, gate DEC-031 + mục tiêu thiết kế (Q10).
//! Báo cáo chỉ chứa số liệu tổng hợp: không đường dẫn, không ảnh, không tên ảnh.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

pub mod hungarian;
pub mod import;
pub mod model;
pub mod report;
pub mod score;
pub mod stats;

/// Lỗi của harness.
#[derive(Debug, thiserror::Error)]
pub enum EvalError {
    #[error("đọc/ghi tệp lỗi: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON không hợp lệ: {0}")]
    Json(#[from] serde_json::Error),
    #[error("dữ liệu không hợp lệ: {0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, EvalError>;
