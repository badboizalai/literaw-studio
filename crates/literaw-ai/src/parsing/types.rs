//! Hợp đồng kiểu dữ liệu và trait cho face/skin parsing (SPEC-M04, `contracts/parsing_types.rs`,
//! `contracts/mask-format.md`).
#![forbid(unsafe_code)]

use std::{borrow::Cow, collections::BTreeMap, sync::Arc};

use tokio_util::sync::CancellationToken;

use crate::{
    face::{Affine2, FaceError, FaceId},
    runtime::AiError,
};

/// Ngưỡng tin cậy tối thiểu; nhỏ hơn → `low_confidence = true` (REQ-M04-08).
pub const LOW_CONFIDENCE_THRESHOLD: f32 = 0.6;

/// Mã `u8` của các lớp mask (SPEC-M04 `contracts/mask-format.md` §2).
/// Chỉ được thêm vào cuối; `255` dành riêng cho `face_owner` trong LRMK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum MaskClass {
    FaceSkin = 1,
    BodySkin = 2,
    Neck = 3,
    /// Dẫn xuất: `max(face_skin, body_skin)`.
    SkinAll = 4,
    Hair = 5,
    Clothes = 6,
    Others = 7,
    Person = 8,
    EyeL = 9,
    EyeR = 10,
    IrisL = 11,
    IrisR = 12,
    /// Dẫn xuất: `eye_l - iris_l`.
    ScleraL = 13,
    /// Dẫn xuất: `eye_r - iris_r`.
    ScleraR = 14,
    BrowL = 15,
    BrowR = 16,
    LipUpper = 17,
    LipLower = 18,
    MouthInner = 19,
    Teeth = 20,
    UnderEyeL = 21,
    UnderEyeR = 22,
    Nostrils = 23,
    /// Dẫn xuất: `max(eye⊕, brow⊕, lips⊕, mouth_inner, nostrils)`.
    Protect = 24,
    /// SPEC-M05: chủ thể chính toàn ảnh.
    Subject = 25,
    /// SPEC-M05: bầu trời toàn ảnh.
    Sky = 26,
}

impl MaskClass {
    /// Lớp dẫn xuất tính khi truy vấn `MaskSet::plane`, không bắt buộc lưu trên đĩa.
    #[must_use]
    pub const fn is_derived(self) -> bool {
        matches!(
            self,
            Self::SkinAll | Self::ScleraL | Self::ScleraR | Self::Protect
        )
    }

    /// `true` nếu lớp gắn với từng khuôn mặt (plane cục bộ hoặc mặt sở hữu).
    #[must_use]
    pub const fn is_per_face(self) -> bool {
        !matches!(
            self,
            Self::BodySkin
                | Self::SkinAll
                | Self::Hair
                | Self::Clothes
                | Self::Others
                | Self::Person
                | Self::Subject
                | Self::Sky
        )
    }

    /// Mã `u8` dùng trong định dạng LRMK.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Chuyển từ mã `u8` LRMK về `MaskClass`.
    #[must_use]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::FaceSkin),
            2 => Some(Self::BodySkin),
            3 => Some(Self::Neck),
            4 => Some(Self::SkinAll),
            5 => Some(Self::Hair),
            6 => Some(Self::Clothes),
            7 => Some(Self::Others),
            8 => Some(Self::Person),
            9 => Some(Self::EyeL),
            10 => Some(Self::EyeR),
            11 => Some(Self::IrisL),
            12 => Some(Self::IrisR),
            13 => Some(Self::ScleraL),
            14 => Some(Self::ScleraR),
            15 => Some(Self::BrowL),
            16 => Some(Self::BrowR),
            17 => Some(Self::LipUpper),
            18 => Some(Self::LipLower),
            19 => Some(Self::MouthInner),
            20 => Some(Self::Teeth),
            21 => Some(Self::UnderEyeL),
            22 => Some(Self::UnderEyeR),
            23 => Some(Self::Nostrils),
            24 => Some(Self::Protect),
            25 => Some(Self::Subject),
            26 => Some(Self::Sky),
            _ => None,
        }
    }

    /// Tên `snake_case` ổn định cho `mask_key` và tham chiếu sidecar.
    #[must_use]
    pub const fn as_snake_case(self) -> &'static str {
        match self {
            Self::FaceSkin => "face_skin",
            Self::BodySkin => "body_skin",
            Self::Neck => "neck",
            Self::SkinAll => "skin_all",
            Self::Hair => "hair",
            Self::Clothes => "clothes",
            Self::Others => "others",
            Self::Person => "person",
            Self::EyeL => "eye_l",
            Self::EyeR => "eye_r",
            Self::IrisL => "iris_l",
            Self::IrisR => "iris_r",
            Self::ScleraL => "sclera_l",
            Self::ScleraR => "sclera_r",
            Self::BrowL => "brow_l",
            Self::BrowR => "brow_r",
            Self::LipUpper => "lip_upper",
            Self::LipLower => "lip_lower",
            Self::MouthInner => "mouth_inner",
            Self::Teeth => "teeth",
            Self::UnderEyeL => "under_eye_l",
            Self::UnderEyeR => "under_eye_r",
            Self::Nostrils => "nostrils",
            Self::Protect => "protect",
            Self::Subject => "subject",
            Self::Sky => "sky",
        }
    }
}

/// Cấp năng lực parsing (REQ-M04-09, plan §2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Capability {
    None = 0,
    Basic = 1,
    Reduced = 2,
    Full = 3,
}

impl Capability {
    #[must_use]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::None),
            1 => Some(Self::Basic),
            2 => Some(Self::Reduced),
            3 => Some(Self::Full),
            _ => None,
        }
    }
}

/// Nguồn tạo ra một `MaskPlane` (REQ-M04-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum MaskSource {
    Multiclass = 0,
    Segmenter = 1,
    Polygon = 2,
    Classic = 3,
    Heuristic = 4,
}

impl MaskSource {
    #[must_use]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Multiclass),
            1 => Some(Self::Segmenter),
            2 => Some(Self::Polygon),
            3 => Some(Self::Classic),
            4 => Some(Self::Heuristic),
            _ => None,
        }
    }
}

/// Plane mask R8 tuyến tính (`α = v / 255`); `to_analysis` ánh xạ pixel plane → khung O chuẩn hóa.
/// Cố ý không có `Debug`: dữ liệu pixel mask không được lọt vào log (REQ-M04-18).
#[derive(Clone, PartialEq)]
pub struct MaskPlane {
    pub w: u32,
    pub h: u32,
    pub to_analysis: Affine2,
    pub data: Arc<[u8]>,
    pub confidence: f32,
    pub low_confidence: bool,
    pub source: MaskSource,
}

impl MaskPlane {
    /// Tạo plane mới, tự gán `low_confidence` theo [`LOW_CONFIDENCE_THRESHOLD`].
    #[must_use]
    pub fn new(
        w: u32,
        h: u32,
        to_analysis: Affine2,
        data: Arc<[u8]>,
        confidence: f32,
        source: MaskSource,
    ) -> Self {
        let confidence = confidence.clamp(0.0, 1.0);
        Self {
            w,
            h,
            to_analysis,
            data,
            confidence,
            low_confidence: confidence < LOW_CONFIDENCE_THRESHOLD,
            source,
        }
    }
}

/// Tập plane cục bộ gắn với một khuôn mặt.
/// Cố ý không có `Debug` vì chứa dữ liệu pixel mask (REQ-M04-18).
#[derive(Clone, PartialEq)]
pub struct FaceMasks {
    pub face_id: FaceId,
    pub planes: BTreeMap<MaskClass, MaskPlane>,
}

/// Hợp đồng đầu ra duy nhất của `A03 PersonParsing` (REQ-M04-07, `contracts/mask-format.md`).
/// Cố ý không có `Debug` vì chứa dữ liệu pixel mask (REQ-M04-18).
#[derive(Clone, PartialEq)]
pub struct MaskSet {
    pub capability: Capability,
    /// Blake3 của `FaceSet` đầu vào; khác `FaceSet` hiện tại ⇒ cache miss (REQ-M04-12).
    pub faceset_hash: [u8; 32],
    /// Độ phân giải mask toàn cục (cạnh dài = `min(cạnh gốc, 4096)`).
    pub mask_w: u32,
    pub mask_h: u32,
    pub global: BTreeMap<MaskClass, MaskPlane>,
    /// Cùng thứ tự `FaceSet` (diện tích giảm dần).
    pub faces: Vec<FaceMasks>,
    /// `u8` chỉ số mặt sở hữu `face_skin`; `255` = không thuộc mặt nào.
    pub face_owner: Option<MaskPlane>,
    /// Danh sách `"id@version"` các model đã dùng.
    pub models: Vec<String>,
    pub impl_version: u32,
}

impl MaskSet {
    /// Lấy plane cho `class` (và `face` nếu là lớp theo mặt).
    /// Lớp dẫn xuất (`SkinAll`, `ScleraL`, `ScleraR`, `Protect`) được tính khi gọi.
    /// Trả `None` nếu cấp hiện tại không có lớp hoặc không tìm thấy mặt.
    #[must_use]
    pub fn plane(&self, class: MaskClass, face: Option<&FaceId>) -> Option<Cow<'_, MaskPlane>> {
        match class {
            MaskClass::SkinAll => self.derive_skin_all(),
            MaskClass::ScleraL => self.derive_sclera(*face?, MaskClass::EyeL, MaskClass::IrisL),
            MaskClass::ScleraR => self.derive_sclera(*face?, MaskClass::EyeR, MaskClass::IrisR),
            MaskClass::Protect => self.derive_protect(*face?),
            MaskClass::FaceSkin => {
                if let Some(&id) = face {
                    self.face_skin_for(id)
                } else {
                    self.global.get(&MaskClass::FaceSkin).map(Cow::Borrowed)
                }
            }
            c if c.is_per_face() => {
                let fm = self.find_face(*face?)?;
                fm.planes.get(&c).map(Cow::Borrowed)
            }
            c => self.global.get(&c).map(Cow::Borrowed),
        }
    }

    fn find_face(&self, id: FaceId) -> Option<&FaceMasks> {
        self.faces.iter().find(|f| f.face_id == id)
    }

    fn derive_skin_all(&self) -> Option<Cow<'_, MaskPlane>> {
        match (
            self.global.get(&MaskClass::FaceSkin),
            self.global.get(&MaskClass::BodySkin),
        ) {
            (Some(fs), Some(bs))
                if fs.w == bs.w && fs.h == bs.h && fs.data.len() == bs.data.len() =>
            {
                let data: Vec<u8> = fs
                    .data
                    .iter()
                    .zip(bs.data.iter())
                    .map(|(&a, &b)| a.max(b))
                    .collect();
                Some(Cow::Owned(MaskPlane {
                    w: fs.w,
                    h: fs.h,
                    to_analysis: fs.to_analysis,
                    data: Arc::from(data),
                    confidence: fs.confidence.min(bs.confidence),
                    low_confidence: fs.low_confidence || bs.low_confidence,
                    source: fs.source,
                }))
            }
            (Some(fs), _) => Some(Cow::Borrowed(fs)),
            (None, Some(bs)) => Some(Cow::Borrowed(bs)),
            (None, None) => None,
        }
    }

    fn derive_sclera(
        &self,
        id: FaceId,
        eye_class: MaskClass,
        iris_class: MaskClass,
    ) -> Option<Cow<'_, MaskPlane>> {
        let fm = self.find_face(id)?;
        let eye = fm.planes.get(&eye_class)?;
        if let Some(iris) = fm.planes.get(&iris_class)
            && iris.w == eye.w
            && iris.h == eye.h
            && iris.data.len() == eye.data.len()
        {
            let data: Vec<u8> = eye
                .data
                .iter()
                .zip(iris.data.iter())
                .map(|(&e, &i)| e.saturating_sub(i))
                .collect();
            return Some(Cow::Owned(MaskPlane {
                w: eye.w,
                h: eye.h,
                to_analysis: eye.to_analysis,
                data: Arc::from(data),
                confidence: eye.confidence.min(iris.confidence),
                low_confidence: eye.low_confidence || iris.low_confidence,
                source: eye.source,
            }));
        }
        Some(Cow::Borrowed(eye))
    }

    fn derive_protect(&self, id: FaceId) -> Option<Cow<'_, MaskPlane>> {
        const PARTS: [MaskClass; 8] = [
            MaskClass::EyeL,
            MaskClass::EyeR,
            MaskClass::BrowL,
            MaskClass::BrowR,
            MaskClass::LipUpper,
            MaskClass::LipLower,
            MaskClass::MouthInner,
            MaskClass::Nostrils,
        ];
        let fm = self.find_face(id)?;
        if let Some(stored) = fm.planes.get(&MaskClass::Protect) {
            return Some(Cow::Borrowed(stored));
        }
        let mut iter = PARTS.iter().filter_map(|c| fm.planes.get(c));
        let first = iter.next()?;
        let mut acc = first.data.to_vec();
        let mut conf = first.confidence;
        let mut low = first.low_confidence;
        for plane in iter {
            if plane.w == first.w && plane.h == first.h && plane.data.len() == acc.len() {
                for (dst, &src) in acc.iter_mut().zip(plane.data.iter()) {
                    *dst = (*dst).max(src);
                }
                conf = conf.min(plane.confidence);
                low = low || plane.low_confidence;
            }
        }
        Some(Cow::Owned(MaskPlane {
            w: first.w,
            h: first.h,
            to_analysis: first.to_analysis,
            data: Arc::from(acc),
            confidence: conf,
            low_confidence: low,
            source: first.source,
        }))
    }

    fn face_skin_for(&self, id: FaceId) -> Option<Cow<'_, MaskPlane>> {
        let idx = self.faces.iter().position(|f| f.face_id == id)?;
        if let Some(stored) = self.faces[idx].planes.get(&MaskClass::FaceSkin) {
            return Some(Cow::Borrowed(stored));
        }
        let fs = self.global.get(&MaskClass::FaceSkin)?;
        let owner = self.face_owner.as_ref()?;
        let owner_idx = u8::try_from(idx).ok().filter(|&v| v < u8::MAX)?;
        if owner.w != fs.w || owner.h != fs.h || owner.data.len() != fs.data.len() {
            return None;
        }
        let data: Vec<u8> = fs
            .data
            .iter()
            .zip(owner.data.iter())
            .map(|(&v, &o)| if o == owner_idx { v } else { 0 })
            .collect();
        Some(Cow::Owned(MaskPlane {
            w: fs.w,
            h: fs.h,
            to_analysis: fs.to_analysis,
            data: Arc::from(data),
            confidence: fs.confidence,
            low_confidence: fs.low_confidence,
            source: fs.source,
        }))
    }
}

/// Tham số chạy `A03 PersonParsing` (không chứa bất kỳ tham số develop nào).
#[derive(Debug, Clone, PartialEq)]
pub struct ParseOptions {
    /// Số mặt tối đa chạy ROI riêng (mặc định 8, khoảng 1..=16 — DEC-158, REQ-P02-31).
    pub max_parse_faces: u16,
    /// `None` = tất cả lớp theo cấp năng lực hiện tại.
    pub classes: Option<Vec<MaskClass>>,
    /// Giới hạn cấp từ param `ai.parsing.capability` (`auto|full` → `Full`, `lite` → `Reduced`).
    pub max_capability: Capability,
    /// Trọng số lượt toàn ảnh khi hợp nhất xác suất (`w_G = 0.25`).
    pub global_weight: f32,
    /// Cạnh ROI mặt so với `face_h` (`3.0`).
    pub roi_scale_face_h: f32,
    /// Cạnh dài tối đa của mask toàn cục (`4096`).
    pub mask_long_edge: u32,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            max_parse_faces: 8,
            classes: None,
            max_capability: Capability::Full,
            global_weight: 0.25,
            roi_scale_face_h: 3.0,
            mask_long_edge: 4096,
        }
    }
}

/// Selfie Multiclass (6 lớp). Trả xác suất NHWC 256²×6 (softmax nằm trong model — F03).
pub trait FaceParser: Send + Sync {
    fn model_id(&self) -> &'static str;
    fn classes(&self) -> &'static [&'static str];

    /// # Errors
    /// [`ParseError::Cancelled`]; [`ParseError::Ai`] khi runtime/model lỗi.
    fn infer(&self, rgb8_256: &[u8], cancel: &CancellationToken) -> Result<Vec<f32>, ParseError>;
}

/// Selfie Segmenter 2 lớp (cấp Reduced). Trả xác suất người 256².
pub trait PersonSegmenter: Send + Sync {
    fn model_id(&self) -> &'static str;

    /// # Errors
    /// [`ParseError::Cancelled`]; [`ParseError::Ai`] khi runtime/model lỗi.
    fn infer(
        &self,
        rgb8: &[u8],
        w: u32,
        h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError>;
}

/// Tham số giãn/co và feather theo IOD cho raster polygon SDF (plan §2.4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolygonStyle {
    pub dilate_iod: f32,
    pub feather_iod: f32,
}

/// Raster polygon và hình tròn anti-alias theo SDF (REQ-M04-03).
pub trait PolygonRasterizer {
    fn raster(
        &self,
        poly: &[[f32; 2]],
        style: &PolygonStyle,
        iod_local_px: f32,
        w: u32,
        h: u32,
    ) -> Vec<u8>;
    fn circle(&self, c: [f32; 2], r: f32, feather: f32, w: u32, h: u32) -> Vec<u8>;
}

/// Mô hình màu da cổ điển theo mặt trong Oklab (REQ-M04-10, plan §2.7).
/// Cố ý không có `Debug`: thống kê màu da cá nhân không được lọt vào log (REQ-M04-18).
#[derive(Clone, Copy, PartialEq)]
pub struct SkinColorModel {
    pub mu_ab: [f32; 2],
    pub sigma_ab: [[f32; 2]; 2],
    pub l_lo: f32,
    pub l_hi: f32,
    pub k: f32,
    pub from_fixed_ycbcr: bool,
}

/// Ước lượng xác suất da cổ điển từ mẫu Oklab.
pub trait ClassicSkinModel {
    /// Trả `None` nếu `< 200` mẫu hợp lệ.
    fn fit(&self, oklab_samples: &[[f32; 3]]) -> Option<SkinColorModel>;
    fn prob(&self, m: &SkinColorModel, oklab: &[[f32; 3]]) -> Vec<f32>;
}

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    /// `E_MODEL_REQUIRED` / `E_MODEL_INTEGRITY` / `E_AI_FAILED` (từ `AiError` M02).
    #[error(transparent)]
    Ai(AiError),
    /// `E_NO_FACE` (chỉ cho task `face_parts`).
    #[error("no face")]
    NoFace,
    #[error("cancelled")]
    Cancelled,
    /// Cache LRMK hỏng → coi là miss, không lộ ra UI.
    #[error("bad cache: {0}")]
    BadCache(String),
}

impl From<AiError> for ParseError {
    fn from(error: AiError) -> Self {
        match error {
            AiError::Cancelled => Self::Cancelled,
            other => Self::Ai(other),
        }
    }
}

impl From<FaceError> for ParseError {
    fn from(error: FaceError) -> Self {
        match error {
            FaceError::Cancelled => Self::Cancelled,
            FaceError::Ai(e) => Self::Ai(e),
            FaceError::Source(msg) => Self::Ai(AiError::Runtime(msg)),
        }
    }
}
