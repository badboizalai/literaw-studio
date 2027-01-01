//! Điều phối `PersonParsingService` (A03): chọn cấp theo gate M02 + `ai.parsing.capability`,
//! chạy suy luận/fallback và ghép thành `MaskSet` (SPEC-M04 REQ-M04-04/07/08/09/11, plan §2.2/2.5/2.8).
#![forbid(unsafe_code)]

use std::{borrow::Cow, collections::BTreeMap, sync::Arc};

use literaw_ai::{
    face::{Affine2, AnalysisImage, AnalysisSource, Face, FaceSet},
    parsing::{
        CLASS_BACKGROUND, CLASS_BODY_SKIN, CLASS_CLOTHES, CLASS_FACE_SKIN, CLASS_HAIR,
        CLASS_OTHERS, Capability, FaceMasks, FaceParser, MaskClass, MaskPlane, MaskSet, MaskSource,
        ParseError, ParseOptions, PersonSegmenter, SelfieMulticlass, SelfieSegmenter,
        infer_multiclass, mask_dimensions, raster_face_parts, upsample_prob_bilinear,
    },
    registry::ModelRegistry,
    runtime::{AiError, Precision},
    service::{InferenceService, Priority},
};
use tokio_util::sync::CancellationToken;

use crate::{
    graph::{AiCachePort, NodeDesc, NodeId, analysis_key, default_registry},
    mask::refine::joint_bilateral_quarter,
    params::{AiParsing, Capability as ParamCapability, DevelopParams, params_hash},
};

use super::{
    classic::{
        estimate_classic_skin, reduced_skin_probs, sample_skin_patches, srgb8_image_to_oklab,
    },
    compose::{
        alpha_to_u8, assign_face_owners, body_skin_compose, face_skin_compose,
        face_skin_to_u8_protected, global_protect_map, global_to_analysis, neck_mask_for_face,
    },
    confidence::{
        aggregate_face_quality, face_quality_factor, plane_confidence, polygon_confidence,
        scene_quality_factor,
    },
    teeth::{teeth_mask_local, teeth_prob},
};

/// Phiên bản thuật toán `A03 PersonParsing` (khớp `NodeDesc("A03").impl_version`).
pub const PARSING_IMPL_VERSION: u32 = 1;

/// Điều phối `A03 PersonParsing` (`contracts/parsing_types.rs`).
pub trait PersonParsingService: Send + Sync {
    /// Cấp năng lực tối đa hiện khả dụng theo gate M02 và model sẵn có (không phụ thuộc ảnh cụ thể).
    fn capability(&self) -> Capability;

    /// Chạy parsing cho ảnh phân tích `img` + `faces` và ghép thành [`MaskSet`].
    ///
    /// # Errors
    /// [`ParseError::Cancelled`] khi bị hủy; [`ParseError::Ai`] khi đầu vào/nguồn ảnh không hợp lệ.
    /// Lỗi model/gate không làm fail mà tự hạ cấp (`Full → Reduced → Basic → None`, REQ-M04-09).
    fn parse(
        &self,
        src: &dyn AnalysisSource,
        img: &AnalysisImage,
        faces: &FaceSet,
        opts: &ParseOptions,
        cancel: &CancellationToken,
    ) -> Result<MaskSet, ParseError>;
}

/// Ánh xạ param `ai.parsing.capability` (P02) sang trần [`Capability`] (REQ-M04-09, plan §2.2):
/// `auto` / `full` → `Capability::Full`, `lite` → `Capability::Reduced`.
#[must_use]
pub const fn max_capability_from_param(cap: ParamCapability) -> Capability {
    match cap {
        ParamCapability::Auto | ParamCapability::Full => Capability::Full,
        ParamCapability::Lite => Capability::Reduced,
    }
}

/// Dựng [`ParseOptions`] từ section `ai.parsing` của `DevelopParams`.
#[must_use]
#[allow(clippy::cast_sign_loss)] // đã kẹp trong 1..=16
pub fn parse_options_from_params(p: &AiParsing) -> ParseOptions {
    ParseOptions {
        max_parse_faces: p.max_parse_faces.clamp(1, 16) as u16,
        max_capability: max_capability_from_param(p.capability),
        ..ParseOptions::default()
    }
}

#[inline]
fn update_f32(h: &mut blake3::Hasher, v: f32) {
    let canonical = if v == 0.0 { 0.0f32 } else { v };
    h.update(&canonical.to_le_bytes());
}

/// Băm xác định blake3 của [`FaceSet`] (bỏ qua `timings_ms`, `precision`, `provider_class` —
/// REQ-M04-12, DEC-069). Khác `FaceSet` hiện tại ⇒ cache miss.
#[must_use]
pub fn faceset_hash(faces: &FaceSet) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"LRFS-HASH-V1");
    h.update(&faces.impl_version.to_le_bytes());
    h.update(&faces.space.width_px_full.to_le_bytes());
    h.update(&faces.space.height_px_full.to_le_bytes());
    h.update(&[faces.space.orientation]);
    h.update(&faces.space.lens_profile_hash);
    h.update(&faces.rejected_count.to_le_bytes());

    h.update(&(faces.models.len() as u64).to_le_bytes());
    for m in &faces.models {
        h.update(&(m.len() as u64).to_le_bytes());
        h.update(m.as_bytes());
    }

    h.update(&(faces.faces.len() as u64).to_le_bytes());
    for f in &faces.faces {
        h.update(&f.face_id.0.to_le_bytes());
        for v in [
            f.bbox.x,
            f.bbox.y,
            f.bbox.w,
            f.bbox.h,
            f.score,
            f.iod_px,
            f.face_w_px,
            f.face_h_px,
            f.pose.roll_deg,
            f.pose.yaw_deg,
            f.pose.pitch_deg,
        ] {
            update_f32(&mut h, v);
        }
        match f.presence {
            Some(p) => {
                h.update(&[1]);
                update_f32(&mut h, p);
            }
            None => {
                h.update(&[0]);
            }
        }
        for kp in &f.keypoints.0 {
            update_f32(&mut h, kp.x);
            update_f32(&mut h, kp.y);
        }
        match f.landmarks.as_deref() {
            Some(lm) => {
                h.update(&[1]);
                for p in lm {
                    update_f32(&mut h, p.x);
                    update_f32(&mut h, p.y);
                    update_f32(&mut h, p.z);
                }
            }
            None => {
                h.update(&[0]);
            }
        }
        let q_bits = u8::from(f.quality.too_small)
            | (u8::from(f.quality.profile) << 1)
            | (u8::from(f.quality.occluded_partial) << 2)
            | (u8::from(f.quality.low_light) << 3)
            | (u8::from(f.quality.cut_by_frame) << 4);
        h.update(&[q_bits, f.roi_passes]);
    }
    *h.finalize().as_bytes()
}

enum ParsingBackend {
    Direct {
        multiclass: Option<(Arc<dyn FaceParser>, String)>,
        segmenter: Option<(Arc<dyn PersonSegmenter>, String)>,
    },
    Registry {
        service: Arc<InferenceService>,
        registry: Arc<ModelRegistry>,
        priority: Priority,
    },
}

/// Hiện thực mặc định của [`PersonParsingService`] (A03): ghép Multiclass/Segmenter + polygon +
/// skin cổ điển + joint bilateral + teeth + confidence + `face_owner` → [`MaskSet`].
pub struct PersonParsingPipeline {
    backend: ParsingBackend,
}

struct ParsingCache<'a> {
    port: &'a dyn AiCachePort,
    node: &'static NodeDesc,
    params_hash: [u8; 32],
    ctx_hash: &'a [u8; 32],
    faceset_hash: [u8; 32],
    cancel: &'a CancellationToken,
}

fn run_cached_tier(
    cache: Option<&ParsingCache<'_>>,
    capability: Capability,
    models: &[&str],
    infer: impl FnOnce() -> Result<MaskSet, ParseError>,
) -> Result<MaskSet, ParseError> {
    let Some(cache) = cache else {
        return infer();
    };
    let key = analysis_key(cache.node, &cache.params_hash, cache.ctx_hash, models);
    let cached = cache
        .port
        .get(&key)
        .and_then(|bytes| MaskSet::from_bytes(&bytes).ok());
    if cache.cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    if let Some(set) = cached
        && set.faceset_hash == cache.faceset_hash
        && set.impl_version == PARSING_IMPL_VERSION
        && set.capability == capability
        && set
            .models
            .iter()
            .map(String::as_str)
            .eq(models.iter().copied())
    {
        return Ok(set);
    }
    let set = super::node::dispatch_a03(models, infer)?;
    if cache.cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    let bytes = set.to_bytes();
    if cache.cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    if !bytes.is_empty() {
        cache.port.put(key, &bytes);
    }
    Ok(set)
}

impl PersonParsingPipeline {
    /// Khởi tạo trực tiếp với các adapter model (hữu ích cho kiểm thử hoặc ghép thủ công).
    #[must_use]
    pub fn new(
        multiclass: Option<(Arc<dyn FaceParser>, String)>,
        segmenter: Option<(Arc<dyn PersonSegmenter>, String)>,
    ) -> Self {
        Self {
            backend: ParsingBackend::Direct {
                multiclass,
                segmenter,
            },
        }
    }

    /// Khởi tạo qua `InferenceService` + `ModelRegistry` của M02 (mọi truy cập model đều đi qua
    /// `LicenseGate`, REQ-M04-01).
    #[must_use]
    pub fn from_registry(
        service: Arc<InferenceService>,
        registry: Arc<ModelRegistry>,
        priority: Priority,
    ) -> Self {
        Self {
            backend: ParsingBackend::Registry {
                service,
                registry,
                priority,
            },
        }
    }

    /// Run A03 with the persistent AI result cache and canonical `ai.parsing` parameters.
    ///
    /// # Errors
    /// As for [`PersonParsingService::parse`]. Corrupt or stale cache entries are recomputed.
    pub fn parse_cached(
        &self,
        src: &dyn AnalysisSource,
        img: &AnalysisImage,
        faces: &FaceSet,
        params: &AiParsing,
        port: &dyn AiCachePort,
        cancel: &CancellationToken,
    ) -> Result<MaskSet, ParseError> {
        let mut canonical = DevelopParams::default();
        canonical.ai.parsing = params.clone();
        let hash = params_hash(&canonical, &["ai.parsing"]);
        self.parse_impl(
            src,
            img,
            faces,
            &parse_options_from_params(params),
            Some((port, hash)),
            cancel,
        )
    }

    fn resolve_multiclass(&self) -> Option<(Arc<dyn FaceParser>, String)> {
        match &self.backend {
            ParsingBackend::Direct { multiclass, .. } => multiclass.clone(),
            ParsingBackend::Registry {
                service,
                registry,
                priority,
            } => {
                let resolved = registry
                    .resolve(SelfieMulticlass::MODEL_ID, Precision::Fp32)
                    .ok()?;
                let parser =
                    SelfieMulticlass::new(Arc::clone(service), &resolved.entry, *priority).ok()?;
                let label = format!("{}@{}", resolved.entry.id, resolved.entry.version);
                Some((Arc::new(parser), label))
            }
        }
    }

    fn resolve_segmenter(&self) -> Option<(Arc<dyn PersonSegmenter>, String)> {
        match &self.backend {
            ParsingBackend::Direct { segmenter, .. } => segmenter.clone(),
            ParsingBackend::Registry {
                service,
                registry,
                priority,
            } => {
                let resolved = registry
                    .resolve(SelfieSegmenter::MODEL_ID, Precision::Fp32)
                    .ok()?;
                let seg =
                    SelfieSegmenter::new(Arc::clone(service), &resolved.entry, *priority).ok()?;
                let label = format!("{}@{}", resolved.entry.id, resolved.entry.version);
                Some((Arc::new(seg), label))
            }
        }
    }

    /// Cấp năng lực hiệu lực cho một `FaceSet` và giới hạn `max_capability` (plan §2.2).
    #[must_use]
    pub fn effective_capability(&self, faces: &FaceSet, max_capability: Capability) -> Capability {
        let has_landmarks = faces.faces.iter().any(|f| f.landmarks.is_some());
        if max_capability >= Capability::Full && self.resolve_multiclass().is_some() {
            return Capability::Full;
        }
        if max_capability >= Capability::Reduced && self.resolve_segmenter().is_some() {
            return Capability::Reduced;
        }
        if max_capability >= Capability::Basic && has_landmarks {
            return Capability::Basic;
        }
        Capability::None
    }
}

impl PersonParsingService for PersonParsingPipeline {
    fn capability(&self) -> Capability {
        if self.resolve_multiclass().is_some() {
            Capability::Full
        } else if self.resolve_segmenter().is_some() {
            Capability::Reduced
        } else {
            Capability::Basic
        }
    }

    fn parse(
        &self,
        src: &dyn AnalysisSource,
        img: &AnalysisImage,
        faces: &FaceSet,
        opts: &ParseOptions,
        cancel: &CancellationToken,
    ) -> Result<MaskSet, ParseError> {
        self.parse_impl(src, img, faces, opts, None, cancel)
    }
}

impl PersonParsingPipeline {
    fn parse_impl(
        &self,
        src: &dyn AnalysisSource,
        img: &AnalysisImage,
        faces: &FaceSet,
        opts: &ParseOptions,
        cache: Option<(&dyn AiCachePort, [u8; 32])>,
        cancel: &CancellationToken,
    ) -> Result<MaskSet, ParseError> {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        let (mask_w, mask_h) = mask_dimensions(&img.space, opts.mask_long_edge);
        if mask_w == 0 || mask_h == 0 {
            return Err(AiError::Runtime("empty analysis space for parsing".into()).into());
        }
        let fs_hash = faceset_hash(faces);
        let has_landmarks = faces.faces.iter().any(|f| f.landmarks.is_some());
        let cache = cache.and_then(|(port, params_hash)| {
            Some(ParsingCache {
                port,
                node: default_registry().get(NodeId("A03"))?,
                params_hash,
                ctx_hash: &img.ctx_hash,
                faceset_hash: fs_hash,
                cancel,
            })
        });

        // Thử chạy cấp cao nhất khả dụng, tự hạ cấp Full → Reduced → Basic → None khi model thiếu,
        // bị gate chặn hoặc gặp lỗi runtime không phục hồi (REQ-M04-09). Hủy luôn trả Cancelled.
        let mut set = if opts.max_capability >= Capability::Full
            && let Some((parser, model_label)) = self.resolve_multiclass()
        {
            match run_cached_tier(cache.as_ref(), Capability::Full, &[&model_label], || {
                run_full(
                    parser.as_ref(),
                    model_label.clone(),
                    src,
                    img,
                    faces,
                    opts,
                    mask_w,
                    mask_h,
                    fs_hash,
                    cancel,
                )
            }) {
                Ok(ms) => ms,
                Err(ParseError::Cancelled) => return Err(ParseError::Cancelled),
                Err(_) => self.run_reduced_or_below(
                    src,
                    img,
                    faces,
                    opts,
                    mask_w,
                    mask_h,
                    fs_hash,
                    has_landmarks,
                    cache.as_ref(),
                    cancel,
                )?,
            }
        } else {
            self.run_reduced_or_below(
                src,
                img,
                faces,
                opts,
                mask_w,
                mask_h,
                fs_hash,
                has_landmarks,
                cache.as_ref(),
                cancel,
            )?
        };

        if let Some(requested) = &opts.classes {
            filter_maskset_classes(&mut set, requested);
        }
        Ok(set)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_reduced_or_below(
        &self,
        src: &dyn AnalysisSource,
        img: &AnalysisImage,
        faces: &FaceSet,
        opts: &ParseOptions,
        mask_w: u32,
        mask_h: u32,
        fs_hash: [u8; 32],
        has_landmarks: bool,
        cache: Option<&ParsingCache<'_>>,
        cancel: &CancellationToken,
    ) -> Result<MaskSet, ParseError> {
        if opts.max_capability >= Capability::Reduced
            && let Some((seg, model_label)) = self.resolve_segmenter()
        {
            match run_cached_tier(cache, Capability::Reduced, &[&model_label], || {
                run_reduced(
                    seg.as_ref(),
                    model_label.clone(),
                    src,
                    img,
                    faces,
                    mask_w,
                    mask_h,
                    fs_hash,
                    cancel,
                )
            }) {
                Ok(ms) => return Ok(ms),
                Err(ParseError::Cancelled) => return Err(ParseError::Cancelled),
                Err(_) => {}
            }
        }
        if opts.max_capability >= Capability::Basic && has_landmarks {
            let model = format!("classic@{PARSING_IMPL_VERSION}");
            return run_cached_tier(cache, Capability::Basic, &[&model], || {
                run_basic(src, img, faces, mask_w, mask_h, fs_hash, cancel)
            });
        }
        run_cached_tier(cache, Capability::None, &[], || {
            Ok(MaskSet {
                capability: Capability::None,
                faceset_hash: fs_hash,
                mask_w,
                mask_h,
                global: BTreeMap::new(),
                faces: Vec::new(),
                face_owner: None,
                models: Vec::new(),
                impl_version: PARSING_IMPL_VERSION,
            })
        })
    }
}

/// Lấy buffer sRGB8 ở đúng kích thước `(mask_w × mask_h)` (dùng lại `img.rgb8` khi cùng kích thước,
/// lấy mẫu từ `AnalysisSource` khi cần độ phân giải cao hơn `img`, hoặc thu nhỏ song tuyến).
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // tọa độ pixel lưới mask ≤ 4096
fn mask_rgb8<'a>(
    src: &dyn AnalysisSource,
    img: &'a AnalysisImage,
    mask_w: u32,
    mask_h: u32,
    cancel: &CancellationToken,
) -> Result<Cow<'a, [u8]>, ParseError> {
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    let expected_img = (img.w as usize)
        .checked_mul(img.h as usize)
        .and_then(|n| n.checked_mul(3))
        .ok_or_else(|| AiError::Runtime("analysis image size overflow".into()))?;
    if img.w == 0 || img.h == 0 || img.rgb8.len() != expected_img {
        return Err(AiError::Runtime("invalid analysis image rgb8 buffer".into()).into());
    }
    if img.w == mask_w && img.h == mask_h {
        return Ok(Cow::Borrowed(&img.rgb8));
    }
    if mask_w > img.w || mask_h > img.h {
        let sampled =
            src.sample_affine(&global_to_analysis(mask_w, mask_h), mask_w, mask_h, cancel)?;
        return Ok(Cow::Owned(sampled));
    }

    // Thu nhỏ song tuyến trực tiếp từ `img.rgb8` xuống `(mask_w × mask_h)`.
    let mut out = vec![0u8; (mask_w as usize) * (mask_h as usize) * 3];
    let sw = img.w as f32;
    let sh = img.h as f32;
    let dw = mask_w as f32;
    let dh = mask_h as f32;
    let max_x = img.w - 1;
    let max_y = img.h - 1;

    for dy in 0..mask_h {
        let sy = ((dy as f32 + 0.5) * sh / dh - 0.5).clamp(0.0, max_y as f32);
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(max_y);
        let fy = sy - y0 as f32;
        let wy0 = 1.0 - fy;
        for dx in 0..mask_w {
            let sx = ((dx as f32 + 0.5) * sw / dw - 0.5).clamp(0.0, max_x as f32);
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(max_x);
            let fx = sx - x0 as f32;
            let wx0 = 1.0 - fx;

            let i00 = ((y0 * img.w + x0) as usize) * 3;
            let i10 = ((y0 * img.w + x1) as usize) * 3;
            let i01 = ((y1 * img.w + x0) as usize) * 3;
            let i11 = ((y1 * img.w + x1) as usize) * 3;
            let dst = ((dy * mask_w + dx) as usize) * 3;
            for c in 0..3 {
                let top = f32::from(img.rgb8[i00 + c]) * wx0 + f32::from(img.rgb8[i10 + c]) * fx;
                let bot = f32::from(img.rgb8[i01 + c]) * wx0 + f32::from(img.rgb8[i11 + c]) * fx;
                out[dst + c] = (top * wy0 + bot * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Ok(Cow::Owned(out))
}

/// Bán kính joint bilateral `(r_skin, r_hair)` theo px lưới mask (plan §2.6).
#[allow(clippy::cast_precision_loss)] // cạnh mask ≤ 4096
fn jb_radii(faces: &FaceSet, img: &AnalysisImage, mask_w: u32, mask_h: u32) -> (f32, f32) {
    let fw = if let Some(primary) = faces.faces.first() {
        let scale = if img.space.width_px_full > 0 {
            mask_w as f32 / img.space.width_px_full as f32
        } else {
            1.0
        };
        if primary.face_w_px.is_finite() && primary.face_w_px > 1.0 {
            primary.face_w_px * scale
        } else {
            primary.bbox.w * mask_w as f32
        }
    } else {
        0.1 * mask_w.max(mask_h) as f32
    };
    let r_skin = (0.02 * fw).clamp(4.0, 32.0);
    let r_hair = (0.015 * fw).clamp(3.0, 24.0);
    (r_skin, r_hair)
}

/// Raster toàn bộ plane polygon + heuristic răng trên plane cục bộ cho từng khuôn mặt.
fn build_face_part_masks(
    src: &dyn AnalysisSource,
    img: &AnalysisImage,
    faces: &FaceSet,
    cancel: &CancellationToken,
) -> Result<Vec<FaceMasks>, ParseError> {
    let mut out = Vec::with_capacity(faces.faces.len());
    for face in &faces.faces {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        let mut planes = if let Some(lm) = face.landmarks.as_deref() {
            let poly_conf = polygon_confidence(face);
            raster_face_parts(lm, &img.space, poly_conf).unwrap_or_default()
        } else {
            BTreeMap::new()
        };

        if let Some(mouth_inner) = planes.get(&MaskClass::MouthInner) {
            let teeth = compute_teeth_plane(src, mouth_inner, face, cancel)?;
            planes.insert(MaskClass::Teeth, teeth);
        }
        out.push(FaceMasks {
            face_id: face.face_id,
            planes,
        });
    }
    Ok(out)
}

/// Tính plane `teeth` trên đúng lưới cục bộ của `mouth_inner`, chỉ lấy mẫu ảnh trong hộp bao
/// `mouth_inner` (có viền 2 px cho open/close + feather 1 px).
#[allow(clippy::cast_precision_loss)] // tọa độ plane cục bộ ≤ vài nghìn px
fn compute_teeth_plane(
    src: &dyn AnalysisSource,
    mouth_inner: &MaskPlane,
    face: &Face,
    cancel: &CancellationToken,
) -> Result<MaskPlane, ParseError> {
    let (w, h) = (mouth_inner.w, mouth_inner.h);
    let len = (w as usize).saturating_mul(h as usize);
    let mut full_teeth = vec![0u8; len];
    if w == 0 || h == 0 || mouth_inner.data.len() != len {
        return Ok(MaskPlane::new(
            w,
            h,
            mouth_inner.to_analysis,
            Arc::from(full_teeth),
            0.0,
            MaskSource::Heuristic,
        ));
    }

    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for y in 0..h {
        let row = (y * w) as usize;
        for x in 0..w {
            if mouth_inner.data[row + x as usize] > 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return Ok(MaskPlane::new(
            w,
            h,
            mouth_inner.to_analysis,
            Arc::from(full_teeth),
            0.0,
            MaskSource::Heuristic,
        ));
    }

    // Mở rộng 2 px để các toán tử 3×3 không bị cắt sát mép khoang miệng.
    let bx0 = x0.saturating_sub(2);
    let by0 = y0.saturating_sub(2);
    let bx1 = (x1 + 2).min(w);
    let by1 = (y1 + 2).min(h);
    let bw = bx1 - bx0;
    let bh = by1 - by0;

    let m = mouth_inner.to_analysis.m;
    let ox = bx0 as f32;
    let oy = by0 as f32;
    let sub_to_analysis = Affine2 {
        m: [
            [m[0][0], m[0][1], m[0][0] * ox + m[0][1] * oy + m[0][2]],
            [m[1][0], m[1][1], m[1][0] * ox + m[1][1] * oy + m[1][2]],
        ],
    };
    let sub_rgb = src.sample_affine(&sub_to_analysis, bw, bh, cancel)?;
    let sub_oklab = srgb8_image_to_oklab(&sub_rgb);

    let mut sub_mouth = vec![0u8; (bw as usize) * (bh as usize)];
    for sy in 0..bh {
        let src_row = ((by0 + sy) * w + bx0) as usize;
        let dst_row = (sy * bw) as usize;
        sub_mouth[dst_row..dst_row + bw as usize]
            .copy_from_slice(&mouth_inner.data[src_row..src_row + bw as usize]);
    }

    let raw_prob = teeth_prob(&sub_oklab, &sub_mouth);
    let sub_teeth = teeth_mask_local(&sub_oklab, &sub_mouth, bw, bh);
    let conf = plane_confidence(
        &sub_teeth,
        Some(&raw_prob),
        face_quality_factor(&face.quality),
    );

    for sy in 0..bh {
        let dst_row = ((by0 + sy) * w + bx0) as usize;
        let src_row = (sy * bw) as usize;
        full_teeth[dst_row..dst_row + bw as usize]
            .copy_from_slice(&sub_teeth[src_row..src_row + bw as usize]);
    }

    Ok(MaskPlane::new(
        w,
        h,
        mouth_inner.to_analysis,
        Arc::from(full_teeth),
        conf,
        MaskSource::Heuristic,
    ))
}

fn compute_maxprob(channels: &[Vec<f32>], n_px: usize) -> Vec<f32> {
    let mut maxprob = vec![0.0f32; n_px];
    for (p, slot) in maxprob.iter_mut().enumerate() {
        let mut best = 0.0f32;
        for ch in channels {
            let v = ch[p];
            if v > best {
                best = v;
            }
        }
        *slot = best;
    }
    maxprob
}

#[allow(clippy::too_many_arguments)]
fn attach_neck_planes(
    faces: &FaceSet,
    face_masks: &mut [FaceMasks],
    body_skin_f: &[f32],
    maxprob: &[f32],
    mask_w: u32,
    mask_h: u32,
    source: MaskSource,
    classic_conf_cap: Option<f32>,
) {
    for (face, fm) in faces.faces.iter().zip(face_masks.iter_mut()) {
        if let Some(mut neck) = neck_mask_for_face(
            face,
            &faces.space,
            body_skin_f,
            Some(maxprob),
            mask_w,
            mask_h,
            source,
        ) {
            if let Some(classic_conf) = classic_conf_cap {
                let cap_conf = classic_conf * face_quality_factor(&face.quality);
                if cap_conf < neck.confidence {
                    neck.confidence = cap_conf.clamp(0.0, 1.0);
                    neck.low_confidence =
                        neck.confidence < literaw_ai::parsing::LOW_CONFIDENCE_THRESHOLD;
                }
            }
            fm.planes.insert(MaskClass::Neck, neck);
        }
    }
}

fn build_face_owner_plane(
    faces: &FaceSet,
    face_skin_u8: &[u8],
    mask_w: u32,
    mask_h: u32,
    source: MaskSource,
) -> Option<MaskPlane> {
    if faces.faces.is_empty() {
        return None;
    }
    let owner_data = assign_face_owners(
        &faces.faces,
        &faces.space,
        mask_w,
        mask_h,
        Some(face_skin_u8),
    );
    Some(MaskPlane::new(
        mask_w,
        mask_h,
        global_to_analysis(mask_w, mask_h),
        Arc::from(owner_data),
        1.0,
        source,
    ))
}

fn probs_to_u8(probs: &[f32]) -> Vec<u8> {
    probs.iter().map(|&v| alpha_to_u8(v)).collect()
}

fn build_global_planes<'a>(
    mask_w: u32,
    mask_h: u32,
    entries: impl IntoIterator<Item = (MaskClass, Vec<u8>, &'a [f32], f32, Option<f32>, MaskSource)>,
) -> BTreeMap<MaskClass, MaskPlane> {
    let to_analysis = global_to_analysis(mask_w, mask_h);
    entries
        .into_iter()
        .map(|(class, data, maxprob, q, cap, source)| {
            let mut conf = plane_confidence(&data, Some(maxprob), q);
            if let Some(c) = cap {
                conf = conf.min(c);
            }
            (
                class,
                MaskPlane::new(mask_w, mask_h, to_analysis, Arc::from(data), conf, source),
            )
        })
        .collect()
}

struct RefinedMulticlass {
    face_skin: Vec<f32>,
    body_skin: Vec<f32>,
    hair: Vec<f32>,
    clothes: Vec<f32>,
    others: Vec<f32>,
    person: Vec<f32>,
    maxprob: Vec<f32>,
}

fn refine_multiclass_planes(
    fused: &[Vec<f32>],
    guide_oklab: &[[f32; 3]],
    mask_w: u32,
    mask_h: u32,
    r_skin: f32,
    r_hair: f32,
) -> RefinedMulticlass {
    let maxprob = compute_maxprob(fused, (mask_w as usize) * (mask_h as usize));
    let mut out = RefinedMulticlass {
        face_skin: fused[CLASS_FACE_SKIN].clone(),
        body_skin: fused[CLASS_BODY_SKIN].clone(),
        hair: fused[CLASS_HAIR].clone(),
        clothes: fused[CLASS_CLOTHES].clone(),
        others: fused[CLASS_OTHERS].clone(),
        person: fused[CLASS_BACKGROUND]
            .iter()
            .map(|&bg| (1.0 - bg).clamp(0.0, 1.0))
            .collect(),
        maxprob,
    };
    let mut refine_planes: Vec<(&mut [f32], f32)> = vec![
        (&mut out.face_skin, r_skin),
        (&mut out.body_skin, r_skin),
        (&mut out.hair, r_hair),
        (&mut out.clothes, r_skin),
        (&mut out.others, r_skin),
        (&mut out.person, r_skin),
    ];
    joint_bilateral_quarter(&mut refine_planes, guide_oklab, mask_w, mask_h);
    out
}

#[allow(clippy::too_many_arguments)]
fn run_full(
    parser: &dyn FaceParser,
    model_label: String,
    src: &dyn AnalysisSource,
    img: &AnalysisImage,
    faces: &FaceSet,
    opts: &ParseOptions,
    mask_w: u32,
    mask_h: u32,
    fs_hash: [u8; 32],
    cancel: &CancellationToken,
) -> Result<MaskSet, ParseError> {
    let pass = infer_multiclass(parser, src, img, faces, opts, cancel)?;
    let fused = pass.fuse_planar(mask_w, mask_h, opts.global_weight, cancel)?;
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }

    let rgb = mask_rgb8(src, img, mask_w, mask_h, cancel)?;
    let guide_oklab = srgb8_image_to_oklab(&rgb);
    let (r_skin, r_hair) = jb_radii(faces, img, mask_w, mask_h);
    let refined = refine_multiclass_planes(&fused, &guide_oklab, mask_w, mask_h, r_skin, r_hair);
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }

    let mut face_masks = build_face_part_masks(src, img, faces, cancel)?;
    let (protect_f, protect_u8) = global_protect_map(&face_masks, mask_w, mask_h);
    let face_skin_f = face_skin_compose(&refined.face_skin, &protect_f, &refined.hair);
    let body_skin_f = body_skin_compose(&refined.body_skin, &refined.hair);
    let face_skin_u8 = face_skin_to_u8_protected(&face_skin_f, &protect_u8);

    let face_owner =
        build_face_owner_plane(faces, &face_skin_u8, mask_w, mask_h, MaskSource::Multiclass);
    attach_neck_planes(
        faces,
        &mut face_masks,
        &body_skin_f,
        &refined.maxprob,
        mask_w,
        mask_h,
        MaskSource::Multiclass,
        None,
    );

    let q_face = aggregate_face_quality(faces);
    let q_scene = scene_quality_factor(faces);
    let src_mc = MaskSource::Multiclass;
    let mp = refined.maxprob.as_slice();
    let global = build_global_planes(
        mask_w,
        mask_h,
        [
            (MaskClass::FaceSkin, face_skin_u8, mp, q_face, None, src_mc),
            (
                MaskClass::BodySkin,
                probs_to_u8(&body_skin_f),
                mp,
                q_scene,
                None,
                src_mc,
            ),
            (
                MaskClass::Hair,
                probs_to_u8(&refined.hair),
                mp,
                q_scene,
                None,
                src_mc,
            ),
            (
                MaskClass::Clothes,
                probs_to_u8(&refined.clothes),
                mp,
                q_scene,
                None,
                src_mc,
            ),
            (
                MaskClass::Others,
                probs_to_u8(&refined.others),
                mp,
                q_scene,
                None,
                src_mc,
            ),
            (
                MaskClass::Person,
                probs_to_u8(&refined.person),
                mp,
                q_scene,
                None,
                src_mc,
            ),
        ],
    );

    Ok(MaskSet {
        capability: Capability::Full,
        faceset_hash: fs_hash,
        mask_w,
        mask_h,
        global,
        faces: face_masks,
        face_owner,
        models: vec![model_label],
        impl_version: PARSING_IMPL_VERSION,
    })
}

/// Ước lượng skin cổ điển tổng hợp cho tất cả khuôn mặt, trả `(prob, min_classic_conf)`.
fn combined_classic_skin(
    rgb: &[u8],
    guide_oklab: &[[f32; 3]],
    mask_w: u32,
    mask_h: u32,
    faces: &FaceSet,
) -> (Vec<f32>, f32) {
    let n_px = (mask_w as usize) * (mask_h as usize);
    let mut classic_prob = vec![0.0f32; n_px];
    let mut worst_conf = 1.0f32;

    for face in &faces.faces {
        let samples = face
            .landmarks
            .as_deref()
            .map(|lm| sample_skin_patches(guide_oklab, mask_w, mask_h, lm))
            .unwrap_or_default();
        let est = estimate_classic_skin(
            rgb,
            guide_oklab,
            mask_w,
            mask_h,
            &samples,
            face.bbox,
            face.landmarks.as_deref(),
        );
        worst_conf = worst_conf.min(est.confidence);
        for (dst, &src_p) in classic_prob.iter_mut().zip(est.prob.iter()) {
            if src_p > *dst {
                *dst = src_p;
            }
        }
    }
    (classic_prob, worst_conf)
}

#[allow(clippy::too_many_arguments)]
fn run_reduced_person_only(
    person_256: &[f32],
    guide_oklab: &[[f32; 3]],
    model_label: String,
    mask_w: u32,
    mask_h: u32,
    r_skin: f32,
    q_scene: f32,
    fs_hash: [u8; 32],
) -> MaskSet {
    let mut person = upsample_prob_bilinear(
        person_256,
        literaw_ai::parsing::SEGMENTER_INPUT_SIZE,
        literaw_ai::parsing::SEGMENTER_INPUT_SIZE,
        mask_w,
        mask_h,
    );
    let person_maxprob: Vec<f32> = person.iter().map(|&p| p.max(1.0 - p)).collect();
    let mut refine_planes: Vec<(&mut [f32], f32)> = vec![(&mut person, r_skin)];
    joint_bilateral_quarter(&mut refine_planes, guide_oklab, mask_w, mask_h);
    let person_u8: Vec<u8> = person.iter().map(|&v| alpha_to_u8(v)).collect();
    let p_conf = plane_confidence(&person_u8, Some(&person_maxprob), q_scene);
    let global = BTreeMap::from([(
        MaskClass::Person,
        MaskPlane::new(
            mask_w,
            mask_h,
            global_to_analysis(mask_w, mask_h),
            Arc::from(person_u8),
            p_conf,
            MaskSource::Segmenter,
        ),
    )]);
    MaskSet {
        capability: Capability::Reduced,
        faceset_hash: fs_hash,
        mask_w,
        mask_h,
        global,
        faces: Vec::new(),
        face_owner: None,
        models: vec![model_label],
        impl_version: PARSING_IMPL_VERSION,
    }
}

#[allow(clippy::too_many_arguments)]
fn run_reduced(
    segmenter: &dyn PersonSegmenter,
    model_label: String,
    src: &dyn AnalysisSource,
    img: &AnalysisImage,
    faces: &FaceSet,
    mask_w: u32,
    mask_h: u32,
    fs_hash: [u8; 32],
    cancel: &CancellationToken,
) -> Result<MaskSet, ParseError> {
    let person_256 = segmenter.infer(&img.rgb8, img.w, img.h, cancel)?;
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }

    let rgb = mask_rgb8(src, img, mask_w, mask_h, cancel)?;
    let guide_oklab = srgb8_image_to_oklab(&rgb);
    let (r_skin, _) = jb_radii(faces, img, mask_w, mask_h);
    let q_scene = scene_quality_factor(faces);

    // Ảnh không có mặt: cấp vẫn Reduced, `faces` rỗng, chỉ có `person` (plan §2.2).
    if faces.faces.is_empty() {
        return Ok(run_reduced_person_only(
            &person_256,
            &guide_oklab,
            model_label,
            mask_w,
            mask_h,
            r_skin,
            q_scene,
            fs_hash,
        ));
    }

    let (classic_prob, classic_conf) =
        combined_classic_skin(&rgb, &guide_oklab, mask_w, mask_h, faces);
    let reduced = reduced_skin_probs(&person_256, &classic_prob, mask_w, mask_h)?;
    let person_maxprob: Vec<f32> = reduced.person.iter().map(|&p| p.max(1.0 - p)).collect();
    let skin_maxprob: Vec<f32> = reduced.skin.iter().map(|&p| p.max(1.0 - p)).collect();

    let mut p_person = reduced.person;
    let mut p_skin = reduced.skin;
    let mut refine_planes: Vec<(&mut [f32], f32)> =
        vec![(&mut p_person, r_skin), (&mut p_skin, r_skin)];
    joint_bilateral_quarter(&mut refine_planes, &guide_oklab, mask_w, mask_h);
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }

    let mut face_masks = build_face_part_masks(src, img, faces, cancel)?;
    let (protect_f, protect_u8) = global_protect_map(&face_masks, mask_w, mask_h);
    let zeros = vec![0.0f32; p_skin.len()];

    let face_skin_f = face_skin_compose(&p_skin, &protect_f, &zeros);
    let body_skin_f = p_skin;
    let face_skin_u8 = face_skin_to_u8_protected(&face_skin_f, &protect_u8);
    let q_face = aggregate_face_quality(faces);

    let face_owner =
        build_face_owner_plane(faces, &face_skin_u8, mask_w, mask_h, MaskSource::Classic);
    attach_neck_planes(
        faces,
        &mut face_masks,
        &body_skin_f,
        &skin_maxprob,
        mask_w,
        mask_h,
        MaskSource::Classic,
        Some(classic_conf),
    );

    let global = build_global_planes(
        mask_w,
        mask_h,
        [
            (
                MaskClass::Person,
                probs_to_u8(&p_person),
                person_maxprob.as_slice(),
                q_scene,
                None,
                MaskSource::Segmenter,
            ),
            (
                MaskClass::FaceSkin,
                face_skin_u8,
                skin_maxprob.as_slice(),
                q_face,
                Some(classic_conf * q_face),
                MaskSource::Classic,
            ),
            (
                MaskClass::BodySkin,
                probs_to_u8(&body_skin_f),
                skin_maxprob.as_slice(),
                q_scene,
                Some(classic_conf * q_scene),
                MaskSource::Classic,
            ),
        ],
    );

    Ok(MaskSet {
        capability: Capability::Reduced,
        faceset_hash: fs_hash,
        mask_w,
        mask_h,
        global,
        faces: face_masks,
        face_owner,
        models: vec![model_label],
        impl_version: PARSING_IMPL_VERSION,
    })
}

fn run_basic(
    src: &dyn AnalysisSource,
    img: &AnalysisImage,
    faces: &FaceSet,
    mask_w: u32,
    mask_h: u32,
    fs_hash: [u8; 32],
    cancel: &CancellationToken,
) -> Result<MaskSet, ParseError> {
    let rgb = mask_rgb8(src, img, mask_w, mask_h, cancel)?;
    let guide_oklab = srgb8_image_to_oklab(&rgb);
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }

    let (mut p_fs, classic_conf) = combined_classic_skin(&rgb, &guide_oklab, mask_w, mask_h, faces);
    let skin_maxprob: Vec<f32> = p_fs.iter().map(|&p| p.max(1.0 - p)).collect();
    let (r_skin, _) = jb_radii(faces, img, mask_w, mask_h);
    let mut refine_planes: Vec<(&mut [f32], f32)> = vec![(&mut p_fs, r_skin)];
    joint_bilateral_quarter(&mut refine_planes, &guide_oklab, mask_w, mask_h);
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }

    let face_masks = build_face_part_masks(src, img, faces, cancel)?;
    let (protect_f, protect_u8) = global_protect_map(&face_masks, mask_w, mask_h);
    let zeros = vec![0.0f32; p_fs.len()];

    let face_skin_f = face_skin_compose(&p_fs, &protect_f, &zeros);
    let face_skin_u8 = face_skin_to_u8_protected(&face_skin_f, &protect_u8);

    let to_analysis = global_to_analysis(mask_w, mask_h);
    let q_face_global = aggregate_face_quality(faces);
    let fs_conf = plane_confidence(&face_skin_u8, Some(&skin_maxprob), q_face_global)
        .min(classic_conf * q_face_global);

    let owner_data = assign_face_owners(
        &faces.faces,
        &img.space,
        mask_w,
        mask_h,
        Some(&face_skin_u8),
    );
    let face_owner = Some(MaskPlane::new(
        mask_w,
        mask_h,
        to_analysis,
        Arc::from(owner_data),
        1.0,
        MaskSource::Classic,
    ));

    let mut global = BTreeMap::new();
    global.insert(
        MaskClass::FaceSkin,
        MaskPlane::new(
            mask_w,
            mask_h,
            to_analysis,
            Arc::from(face_skin_u8),
            fs_conf,
            MaskSource::Classic,
        ),
    );

    Ok(MaskSet {
        capability: Capability::Basic,
        faceset_hash: fs_hash,
        mask_w,
        mask_h,
        global,
        faces: face_masks,
        face_owner,
        models: vec![format!("classic@{PARSING_IMPL_VERSION}")],
        impl_version: PARSING_IMPL_VERSION,
    })
}

/// Lọc `MaskSet` khi `opts.classes` được chỉ định, vẫn giữ các lớp gốc cần thiết để suy diễn
/// `SkinAll`, `ScleraL`, `ScleraR`, `Protect`.
fn filter_maskset_classes(set: &mut MaskSet, requested: &[MaskClass]) {
    let keep = |c: MaskClass| -> bool {
        if requested.contains(&c) {
            return true;
        }
        match c {
            MaskClass::FaceSkin | MaskClass::BodySkin => requested.contains(&MaskClass::SkinAll),
            MaskClass::EyeL | MaskClass::IrisL => requested.contains(&MaskClass::ScleraL),
            MaskClass::EyeR | MaskClass::IrisR => requested.contains(&MaskClass::ScleraR),
            _ => false,
        }
    };
    set.global.retain(|&c, _| keep(c));
    if !keep(MaskClass::FaceSkin) {
        set.face_owner = None;
    }
    for fm in &mut set.faces {
        fm.planes.retain(|&c, _| keep(c));
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        sync::{
            Mutex,
            atomic::{AtomicUsize, Ordering},
        },
    };

    use literaw_ai::{
        face::{AnalysisSpace, FaceError, FaceTimings},
        parsing::SEGMENTER_INPUT_SIZE,
        runtime::ProviderClass,
    };

    use super::*;
    use crate::{
        graph::{AiCachePort, CacheKey, NodeId, analysis_key, default_registry},
        params::{DevelopParams, params_hash},
    };

    #[derive(Default)]
    struct MemoryCache(Mutex<HashMap<CacheKey, Vec<u8>>>);

    impl AiCachePort for MemoryCache {
        fn get(&self, key: &CacheKey) -> Option<Vec<u8>> {
            self.0.lock().unwrap().get(key).cloned()
        }

        fn put(&self, key: CacheKey, bytes: &[u8]) {
            self.0.lock().unwrap().insert(key, bytes.to_vec());
        }
    }

    struct InlineImage;

    impl AnalysisSource for InlineImage {
        fn analysis_image(
            &self,
            _: u32,
            _: &CancellationToken,
        ) -> Result<AnalysisImage, FaceError> {
            panic!("A01 image already supplied");
        }

        fn sample_affine(
            &self,
            _: &Affine2,
            _: u32,
            _: u32,
            _: &CancellationToken,
        ) -> Result<Vec<u8>, FaceError> {
            panic!("fixture fits at mask resolution");
        }
    }

    #[derive(Default)]
    struct CountingSegmenter(AtomicUsize);

    impl PersonSegmenter for CountingSegmenter {
        fn model_id(&self) -> &'static str {
            "segmenter"
        }

        fn infer(
            &self,
            _: &[u8],
            _: u32,
            _: u32,
            _: &CancellationToken,
        ) -> Result<Vec<f32>, ParseError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(vec![
                0.8;
                (SEGMENTER_INPUT_SIZE * SEGMENTER_INPUT_SIZE) as usize
            ])
        }
    }

    // TC-UNIT-PARSE-001
    #[test]
    fn a03_cache_ignores_develop_and_replaces_stale_or_corrupt_entries() {
        let space = AnalysisSpace {
            width_px_full: 4,
            height_px_full: 4,
            orientation: 1,
            lens_profile_hash: [0; 32],
        };
        let img = AnalysisImage {
            w: 4,
            h: 4,
            rgb8: vec![128; 48],
            space,
            exposure_gain: 1.0,
            ctx_hash: [8; 32],
        };
        let mut faces = FaceSet {
            faces: Vec::new(),
            space,
            rejected_count: 0,
            models: Vec::new(),
            precision: Precision::Fp32,
            provider_class: ProviderClass::Cpu,
            impl_version: 1,
            timings_ms: FaceTimings::default(),
        };
        let segmenter = Arc::new(CountingSegmenter::default());
        let pipe =
            PersonParsingPipeline::new(None, Some((segmenter.clone(), "segmenter@1".into())));
        let cache = MemoryCache::default();
        let cancel = CancellationToken::new();
        let mut develop = DevelopParams::default();
        let a03 = default_registry().get(NodeId("A03")).unwrap();
        let key = analysis_key(
            a03,
            &params_hash(&develop, a03.sections),
            &img.ctx_hash,
            &["segmenter@1"],
        );
        let parse = |faces: &FaceSet, params: &AiParsing| {
            pipe.parse_cached(&InlineImage, &img, faces, params, &cache, &cancel)
                .unwrap()
        };

        let initial = parse(&faces, &develop.ai.parsing);
        assert_eq!(initial.capability, Capability::Reduced);
        assert_eq!(cache.get(&key).unwrap(), initial.to_bytes());
        for step in 1_i16..=50 {
            develop.exposure.ev = f32::from(step) / 10.0;
            assert!(parse(&faces, &develop.ai.parsing) == initial);
        }
        assert_eq!(segmenter.0.load(Ordering::Relaxed), 1);

        faces.rejected_count += 1;
        let changed = parse(&faces, &develop.ai.parsing);
        assert_ne!(changed.faceset_hash, initial.faceset_hash);
        assert_eq!(cache.get(&key).unwrap(), changed.to_bytes());
        assert!(parse(&faces, &develop.ai.parsing) == changed);
        assert_eq!(segmenter.0.load(Ordering::Relaxed), 2);

        cache.put(key, b"LRMK");
        assert!(parse(&faces, &develop.ai.parsing) == changed);
        assert_eq!(cache.get(&key).unwrap(), changed.to_bytes());
        assert_eq!(segmenter.0.load(Ordering::Relaxed), 3);
        cancel.cancel();
        assert!(matches!(
            pipe.parse_cached(
                &InlineImage,
                &img,
                &faces,
                &develop.ai.parsing,
                &cache,
                &cancel
            ),
            Err(ParseError::Cancelled)
        ));
    }
}
