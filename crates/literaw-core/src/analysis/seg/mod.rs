//! SPEC-M05 — phân đoạn cảnh cổ điển & AI (A05 `SceneSegmentation`).
#![forbid(unsafe_code)]

use literaw_ai::parsing::ParseError;
use tokio_util::sync::CancellationToken;

pub mod node;
pub mod person;
pub mod saliency_classic;
pub mod schedule;
pub mod sky_classic;
pub mod subject;

pub use node::{
    SceneSegOutput, SceneSegmentationPipeline, SceneSegmenter, SegTask, a05_cache_key,
    run_scene_segmentation,
};
pub use person::{segment_person, segment_person_from_registry};
pub use saliency_classic::classic_focus_saliency;
pub use schedule::{SegSchedule, StageYield, interactive_thread_cap, physical_cores};
pub use sky_classic::{CLASSIC_SKY_IMPL_VERSION, classic_sky, classic_sky_from_analysis};
pub use subject::{SubjectMask, segment_subject};

fn check_cancel(cancel: &CancellationToken) -> Result<(), ParseError> {
    schedule::checkpoint(cancel)
}

/// Nhãn 0 dành cho nền. Các thành phần được đánh số theo pixel đầu tiên theo thứ tự hàng.
fn components(
    foreground: &[bool],
    w: usize,
    diagonals: bool,
    cancel: &CancellationToken,
) -> Result<(Vec<usize>, Vec<usize>), ParseError> {
    let h = foreground.len() / w;
    let mut labels = vec![0; foreground.len()];
    let mut areas = vec![0];
    let mut pending = Vec::new();
    for (seed, &on) in foreground.iter().enumerate() {
        if seed % 4096 == 0 {
            check_cancel(cancel)?;
        }
        if !on || labels[seed] != 0 {
            continue;
        }

        let label = areas.len();
        let mut area = 0;
        labels[seed] = label;
        pending.push(seed);
        while let Some(pixel) = pending.pop() {
            area += 1;
            if area % 4096 == 0 {
                check_cancel(cancel)?;
            }

            let (x, y) = (pixel % w, pixel / w);
            for row in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for col in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    if !diagonals && col != x && row != y {
                        continue;
                    }
                    let neighbor = row * w + col;
                    if foreground[neighbor] && labels[neighbor] == 0 {
                        labels[neighbor] = label;
                        pending.push(neighbor);
                    }
                }
            }
        }
        areas.push(area);
    }
    Ok((labels, areas))
}
