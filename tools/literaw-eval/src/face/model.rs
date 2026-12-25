//! Định dạng JSON chuẩn nội bộ của nhãn và dự đoán (không chứa đường dẫn/ảnh).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{EvalError, Result};

/// Mặt có IOD dưới ngưỡng này không được gán nhãn/không tính (plan §5.2).
pub const MIN_LABELED_IOD_PX: f32 = 12.0;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LabelSet {
    pub images: Vec<LabelImage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LabelImage {
    /// Định danh ẩn danh của ảnh (không phải đường dẫn). Khớp với `PredImage::image_id`.
    pub image_id: String,
    /// Ảnh negative (không có mặt): mọi dự đoán trên ảnh này là false positive.
    #[serde(default)]
    pub negative: bool,
    #[serde(default)]
    pub faces: Vec<LabelFace>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LabelFace {
    /// Mã người (ẩn danh): bootstrap lấy mẫu lại theo người.
    pub person_id: String,
    /// Monk Skin Tone 1–10.
    pub monk: u8,
    /// `[x, y, w, h]` pixel.
    pub bbox: [f32; 4],
    /// 34 điểm theo tên `nme34` (T-M03-03), pixel. Chỉ có ở tập con 200 mặt.
    #[serde(default)]
    pub landmarks: Option<BTreeMap<String, [f32; 2]>>,
    /// IOD (px) do người gán nếu không có landmark.
    #[serde(default)]
    pub iod_px: Option<f32>,
    /// Yaw (độ), nếu có: mặt |yaw| > 60° không tính vào recall bucket IOD ≥ 40.
    #[serde(default)]
    pub yaw_deg: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PredSet {
    pub images: Vec<PredImage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PredImage {
    pub image_id: String,
    #[serde(default)]
    pub faces: Vec<PredFace>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PredFace {
    pub bbox: [f32; 4],
    /// 478 điểm MediaPipe theo pixel ảnh gốc (thứ tự chỉ số chuẩn).
    #[serde(default)]
    pub landmarks: Option<Vec<[f32; 2]>>,
}

/// Ánh xạ `nme34`: tên điểm → chỉ số trong 478 điểm (đọc từ `testdata/face/regions.json`).
#[derive(Debug, Clone)]
pub struct Nme34Map(pub Vec<(String, usize)>);

impl Nme34Map {
    /// Đọc khóa `nme34` từ nội dung `regions.json`.
    ///
    /// # Errors
    /// JSON hỏng, thiếu khóa, hoặc thiếu điểm mống mắt (cần để tính IOD).
    pub fn from_regions_json(text: &str) -> Result<Self> {
        let v: serde_json::Value = serde_json::from_str(text)?;
        let arr = v
            .get("nme34")
            .and_then(|x| x.as_array())
            .ok_or_else(|| EvalError::Invalid("regions.json thiếu `nme34`".into()))?;
        let mut out = Vec::with_capacity(arr.len());
        for e in arr {
            let name = e.get(0).and_then(|x| x.as_str());
            let idx = e.get(1).and_then(serde_json::Value::as_u64);
            match (name, idx) {
                (Some(n), Some(i)) => out.push((n.to_owned(), i as usize)),
                _ => return Err(EvalError::Invalid("mục `nme34` sai dạng".into())),
            }
        }
        let map = Self(out);
        if map.index("iris_left").is_none() || map.index("iris_right").is_none() {
            return Err(EvalError::Invalid(
                "`nme34` thiếu iris_left/iris_right".into(),
            ));
        }
        Ok(map)
    }

    #[must_use]
    pub fn index(&self, name: &str) -> Option<usize> {
        self.0.iter().find(|(n, _)| n == name).map(|p| p.1)
    }
}

impl LabelSet {
    /// Kiểm tra giá trị (Monk 1–10, hộp hữu hạn dương).
    ///
    /// # Errors
    /// Giá trị ngoài miền hợp lệ.
    pub fn validate(&self) -> Result<()> {
        for img in &self.images {
            for f in &img.faces {
                if !(1..=10).contains(&f.monk) {
                    return Err(EvalError::Invalid(format!("Monk ngoài 1–10: {}", f.monk)));
                }
                if f.bbox.iter().any(|x| !x.is_finite()) || f.bbox[2] <= 0.0 || f.bbox[3] <= 0.0 {
                    return Err(EvalError::Invalid("hộp nhãn không hợp lệ".into()));
                }
            }
        }
        Ok(())
    }
}
