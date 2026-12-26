//! Approved contract, SPEC-M05 (CHG-0074).
//! Điều phối ở `literaw-core::analysis::seg`, dùng các kiểu M03/M04 đã merge.
#![forbid(unsafe_code)]

use literaw_ai::{
    face::{AnalysisSource, FaceSet},
    parsing::{MaskSet, ParseError},
};
use tokio_util::sync::CancellationToken;

/// Task chuẩn hóa trước khi lấy khóa A05. Nền dùng Subject rồi đảo ở M01.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegTask {
    Person,
    Subject,
    Sky,
}

/// Kết quả A05 dùng MaskSet/MaskPlane R8 của M04, chỉ có plane toàn cục.
/// MaskClass giữ Person = 8, thêm Subject = 25 và Sky = 26 vào LRMK.
/// MaskSource chỉ dùng Segmenter hoặc Classic; Capability là Reduced hoặc Basic.
/// Sky và nhánh không có FaceSet dùng faceset_hash = [0; 32] trong MaskSet.
/// Confidence của plane và gate phát hành xác định cờ suggestion ở IPC.
pub trait SceneSegmenter: Send + Sync {
    fn run(
        &self,
        source: &dyn AnalysisSource,
        faces: Option<&FaceSet>,
        task: SegTask,
        cancel: &CancellationToken,
    ) -> Result<MaskSet, ParseError>;
}

// Khóa dùng literaw_core::graph::analysis_key và AiCachePort như plan §2.1.
// Dùng ParseError::Ai(AiError) và ParseError::Cancelled như M04.
