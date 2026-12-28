//! SPEC-M05 T-M05-04 — chọn chủ thể từ plane Person hoặc gợi ý cổ điển.

use literaw_ai::{
    face::{AnalysisSource, FaceSet},
    parsing::{MaskPlane, MaskSource, ParseError},
    runtime::AiError,
};
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

use super::{check_cancel, classic_focus_saliency, components};
use crate::graph::ANALYSIS_LONG_EDGE;

const GRID: usize = 4;

pub struct SubjectMask {
    pub plane: MaskPlane,
}

impl SubjectMask {
    /// Đường cổ điển luôn là gợi ý, kể cả khi confidence chạm trần 0,6.
    #[must_use]
    pub fn suggestion(&self) -> bool {
        self.plane.source == MaskSource::Classic || self.plane.low_confidence
    }
}

/// Chọn chủ thể từ kết quả Segmenter và A02. `None` nghĩa là chưa biết có mặt;
/// chỉ FaceSet rỗng từ A02 thành công mới cho phép thử saliency.
/// A01 chỉ được đọc lại khi cần gợi ý cổ điển.
///
/// # Errors
/// Lỗi hủy, plane Person không hợp lệ, lỗi A01 hoặc lỗi Segmenter khi không thể gợi ý.
pub fn segment_subject(
    source: &dyn AnalysisSource,
    faces: Option<&FaceSet>,
    person: Result<&MaskPlane, ParseError>,
    cancel: &CancellationToken,
) -> Result<SubjectMask, ParseError> {
    check_cancel(cancel)?;
    let no_faces = faces.is_some_and(|set| set.faces.is_empty());
    match person {
        Ok(person) => {
            let (w, h) = (person.w as usize, person.h as usize);
            if w == 0 || h == 0 || w.max(h) > 4096 || person.data.len() != w * h {
                return Err(AiError::Runtime("invalid person mask dimensions".into()).into());
            }
            // Đo diện tích ở lưới gốc để bước lấy mẫu 1/4 không đổi ngưỡng 1%.
            let area = person.data.iter().filter(|&&alpha| alpha >= 128).count();
            check_cancel(cancel)?;
            if area * 100 >= w * h {
                let plane = select_people(person, faces, cancel)?;
                return Ok(SubjectMask { plane });
            }
            if !no_faces {
                let plane = person_subject(person, vec![0; w * h], 0.0);
                return Ok(SubjectMask { plane });
            }
        }
        Err(ParseError::Ai(AiError::Cancelled)) => return Err(ParseError::Cancelled),
        Err(ParseError::Ai(_)) if no_faces => {}
        Err(error) => return Err(error),
    }

    let image = source.analysis_image(ANALYSIS_LONG_EDGE, cancel)?;
    let plane = classic_focus_saliency(&image, cancel)?;
    Ok(SubjectMask { plane })
}

fn select_people(
    person: &MaskPlane,
    faces: Option<&FaceSet>,
    cancel: &CancellationToken,
) -> Result<MaskPlane, ParseError> {
    let (w, h) = (person.w as usize, person.h as usize);
    let (grid_w, grid_h) = (w.div_ceil(GRID), h.div_ceil(GRID));
    let mut foreground = vec![false; grid_w * grid_h];
    foreground
        .par_chunks_mut(grid_w)
        .enumerate()
        .for_each(|(gy, row)| {
            let y0 = GRID * gy;
            let y1 = (y0 + GRID).min(h);
            for (gx, on) in row.iter_mut().enumerate() {
                let x0 = GRID * gx;
                let x1 = (x0 + GRID).min(w);
                let sum: usize = (y0..y1)
                    .flat_map(|y| &person.data[y * w + x0..y * w + x1])
                    .map(|&alpha| usize::from(alpha))
                    .sum();
                *on = 2 * sum >= 255 * (x1 - x0) * (y1 - y0);
            }
        });
    let (labels, areas) = components(&foreground, grid_w, true, cancel)?;
    let largest = areas.iter().copied().max().unwrap_or(0);
    let (face_areas, largest_face) = assign_faces(person, faces, &labels, areas.len());
    let mut central = vec![false; areas.len()];
    for (i, &label) in labels.iter().enumerate() {
        let (x, y) = (GRID * (i % grid_w), GRID * (i / grid_w));
        // Giao vùng [20%, 80%] theo diện tích ô, kể cả khi tâm ô ở ngoài.
        if 5 * x < 4 * w && 5 * (x + GRID) > w && 5 * y < 4 * h && 5 * (y + GRID) > h {
            central[label] = true;
        }
    }

    let mut keep = vec![false; areas.len()];
    for label in 1..areas.len() {
        keep[label] = if face_areas[label] > 0.0 {
            face_areas[label] >= 0.25 * largest_face
        } else {
            central[label] && 4 * areas[label] >= largest
        };
    }

    let mut data = vec![0; person.data.len()];
    data.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let grid_offset = y / GRID * grid_w;
        for (x, alpha) in row.iter_mut().enumerate() {
            if keep[labels[grid_offset + x / GRID]] {
                *alpha = person.data[y * w + x];
            }
        }
    });
    check_cancel(cancel)?;

    let confidence = if keep.contains(&true) {
        person.confidence
    } else {
        0.0
    };
    Ok(person_subject(person, data, confidence))
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn assign_faces(
    person: &MaskPlane,
    faces: Option<&FaceSet>,
    labels: &[usize],
    count: usize,
) -> (Vec<f32>, f32) {
    let grid_w = (person.w as usize).div_ceil(GRID);
    let mut face_areas = vec![0.0f32; count];
    let mut largest_face = 0.0f32;
    for face in faces.into_iter().flat_map(|set| &set.faces) {
        let bbox = face.bbox;
        let area = bbox.w * bbox.h;
        let (x, y) = (bbox.x + 0.5 * bbox.w, bbox.y + 0.5 * bbox.h);
        if !area.is_finite()
            || bbox.w <= 0.0
            || bbox.h <= 0.0
            || !(0.0..1.0).contains(&x)
            || !(0.0..1.0).contains(&y)
        {
            continue;
        }
        let px = ((x * person.w as f32) as usize).min(person.w as usize - 1);
        let py = ((y * person.h as f32) as usize).min(person.h as usize - 1);
        let label = labels[(py / GRID) * grid_w + (px / GRID)];
        face_areas[label] = face_areas[label].max(area);
        largest_face = largest_face.max(area);
    }
    (face_areas, largest_face)
}

fn person_subject(person: &MaskPlane, data: Vec<u8>, confidence: f32) -> MaskPlane {
    MaskPlane::new(
        person.w,
        person.h,
        person.to_analysis,
        data.into(),
        confidence,
        MaskSource::Segmenter,
    )
}
