//! Develop's A02/A03 snapshot and the session consumers of the resulting A04 inputs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use literaw_ai::face::{Affine2, AnalysisImage, Face, FaceId, FaceSet, regions};
use literaw_ai::parsing::{Capability, MaskClass, MaskPlane, MaskSet};
use literaw_color::measure::Mt0;
use literaw_color::oklab::OklabWork;
use literaw_core::analysis::parsing::srgb8_to_oklab;
use literaw_core::geom::{GeomMap, Orientation, VignetteParamsGpu};
use literaw_core::graph::develop::{
    FeatureFace, RetouchObservation, demosaic_l0, demosaic_seed_key,
};
use literaw_core::graph::{
    AdapterClass, DevelopConfig, DevelopExecutor, ExecError, FeatureAnalysis, LutLoader, NodeCache,
    PreviewRequest, Quality, RenderCtx, SourceColor,
};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::GuideSource;
use literaw_core::nodes::color_base::ProfileLoader;
use literaw_core::nodes::demosaic::{CfaKind, DemosaicNode, pad::Cfa};
use literaw_core::nodes::denoise::noise_model::estimate_l0_noise;
use literaw_core::nodes::retouch::skin::face_canonical_roi;
use literaw_core::params::{DevelopParams, WbMode, mask::MaskError, params_hash};
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use literaw_core::stats::awb::seed_auto_wb;
use literaw_raw::{LibRawDecoder, RawDecoder};
use literaw_retouch::blemish::source::FaceGrid;
use literaw_retouch::features::{eye::IrisCircle, metrics::FeatureCrop};
use literaw_retouch::liquify::{
    FaceFrame, LineSet, V2, build_person_exclusion, detect_lines, min_line_length,
};
use literaw_retouch::skin::metrics::{SkinMetrics, measurement_level};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::{FEATURE_CROP_W, LiquifyLineData, Measured, SkinBackend, SkinPlane, SkinState};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::retouch_blemish::BlemishPlanes;
use crate::ipc::retouch_faces::{FaceIpcState, RetouchAnalysisStore, parse_face_id};
use crate::session::edit_session::EditSession;
use crate::session::frames::Previews;
use crate::session::scene_masks::{RetouchInput, SceneSegState, scene_digests};

pub(super) struct RetouchRegistration {
    state: Weak<FaceIpcState>,
    inputs: Mutex<(u16, bool, [u8; 32])>,
}

fn inputs(params: &DevelopParams) -> (u16, bool, [u8; 32]) {
    (
        params.geometry.rotate,
        params.geometry.flip_h,
        params_hash(params, &["lens", "ai.face", "ai.parsing"]),
    )
}

const PRE_N15_GROUPS: &[&str] = &[
    "wb",
    "profile",
    "exposure",
    "tone",
    "curve",
    "presence",
    "hsl",
    "vibrance",
    "saturation",
    "grading",
    "look",
    "denoise",
    "lens",
    "geometry",
    "demosaic",
    "ai",
    "masks",
    "heal",
];

impl SkinState {
    pub(crate) fn invalidate_retouch(&self, sid: &str, params: &DevelopParams) {
        if let Some(registered) = self.production.get() {
            let mut previous = registered
                .inputs
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let next = inputs(params);
            if *previous != next {
                *previous = next;
                if let Some(state) = registered.state.upgrade() {
                    state.invalidate(sid);
                }
                *self.metrics() = Measured::default();
                *self
                    .detection
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = None;
                self.liquify_strokes().clear();
            }
        }
    }

    pub(crate) fn close_retouch(&self, sid: &str) {
        if let Some(state) = self.production.get().and_then(|r| r.state.upgrade()) {
            state.unregister(sid);
            *self
                .detection
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = None;
            self.changed();
        }
    }
}

pub(in crate::session) fn install_retouch(session: &Arc<EditSession>, previews: &Previews) {
    let Some(state) = &previews.face_ipc else {
        return;
    };
    let registration = RetouchRegistration {
        state: Arc::downgrade(state),
        inputs: Mutex::new(inputs(session.store().get())),
    };
    let source = Arc::new(SessionRetouch {
        session: Arc::downgrade(session),
        image_id: session.image_id().to_owned(),
        service: previews
            .scene_masks
            .as_ref()
            .map(|(service, _)| Arc::clone(service)),
        store: previews.retouch_analysis.clone(),
        ready: Mutex::default(),
        cache: Arc::clone(&previews.cache),
        profile_loader: Arc::clone(&previews.profile_loader),
        lut_loader: previews.lut_loader.clone(),
        crops: Mutex::default(),
    });
    let _ = session.skin.production.set(registration);
    state.register_session(session.id(), Arc::clone(&source));
    session.set_skin_backend(source);
    if session.closed.is_cancelled() {
        state.unregister(session.id());
    }
}

pub(crate) struct RetouchReady {
    faces: Arc<FaceSet>,
    analysis: Arc<FeatureAnalysis>,
    skin: HashMap<FaceId, SkinPlane>,
    skin_area: HashMap<FaceId, f32>,
    lines: LiquifyLineData,
}

pub(crate) struct SessionRetouch {
    session: Weak<EditSession>,
    image_id: String,
    service: Option<Arc<SceneSegState>>,
    store: RetouchAnalysisStore,
    ready: Mutex<Option<Arc<RetouchReady>>>,
    cache: Arc<dyn NodeCache>,
    profile_loader: ProfileLoader,
    lut_loader: Option<LutLoader>,
    crops: Mutex<HashMap<FaceId, FeatureCrop>>,
}

impl SessionRetouch {
    pub(crate) fn analyze(
        &self,
        group_mode: bool,
        cancel: &CancellationToken,
    ) -> Result<(Arc<FaceSet>, Option<RetouchReady>), IpcError> {
        let session = self
            .session
            .upgrade()
            .ok_or_else(|| IpcError::new(ErrorCode::Cancelled))?;
        let service = self
            .service
            .as_ref()
            .ok_or_else(|| IpcError::new(ErrorCode::AiFailed))?;
        let (faces, input) = service.analyze_retouch(&session, group_mode, cancel)?;
        let ready = input.map(|input| RetouchReady::new(Arc::clone(&faces), input));
        Ok((faces, ready))
    }

    pub(crate) fn publish(&self, ready: Option<Arc<RetouchReady>>) {
        if let Some(ready) = &ready {
            self.store.set(
                &self.image_id,
                Arc::clone(&ready.faces),
                Arc::clone(&ready.analysis),
            );
        } else {
            self.store.remove(&self.image_id);
        }
        *self.ready.lock().unwrap_or_else(PoisonError::into_inner) = ready;
    }

    pub(crate) fn release(&self) {
        // The image store supplies the immutable masks to a later closed-sidecar export.
        *self.ready.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.crops
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    pub(crate) fn changed(&self) {
        if let Some(session) = self.session.upgrade() {
            *session.skin.metrics() = Measured::default();
            session.skin.changed();
            session.request_rerender();
        }
    }

    fn ready(&self) -> Option<Arc<RetouchReady>> {
        self.ready
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
impl SessionRetouch {
    fn with_executor<T>(
        &self,
        ready: &RetouchReady,
        session: &EditSession,
        params: &DevelopParams,
        run: impl FnOnce(
            &DevelopExecutor,
            &LinearImage,
            &PreviewPyramid,
            &PreviewRequest<'_>,
        ) -> Result<T, ExecError>,
    ) -> Result<T, ExecError> {
        let cancel = &session.closed;
        session
            .gate
            .wait_idle(cancel)
            .map_err(|_| ExecError::Cancelled)?;
        let image = session.scene_image.get().ok_or(ExecError::Cancelled)?;
        let map = session.preset_map(params).ok_or(ExecError::Cancelled)?;
        let ctx = RenderCtx {
            source_fast_hash: image.fast_hash.clone(),
            decoder_version: LibRawDecoder.version(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter: AdapterClass::Cpu,
        };
        let vignette = VignetteParamsGpu::of_lens(map.lens.as_ref(), map.src_size);
        let demosaic = DemosaicNode::after_open(Arc::clone(&image.raw)).with_vignette(vignette);
        let key = demosaic_seed_key(&ctx, &demosaic, params, Quality::Settled, 0);
        let pixels = demosaic_l0(&demosaic, params, Quality::Settled, 0, cancel)?;
        let mut pyramid = PreviewPyramid::new(pixels.w, pixels.h);
        pyramid
            .build_from(0, &pixels)
            .map_err(|err| ExecError::Other(err.to_string()))?;
        let cfa = match image.raw.cfa {
            Cfa::Bayer(_) => Some(CfaKind::Bayer),
            Cfa::XTrans(_) => Some(CfaKind::XTrans),
            Cfa::None => None,
        };
        let mut executor = DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::Raw(Arc::clone(&image.color)),
                long_edge_l0: pixels.w.max(pixels.h),
                noise_model: DevelopExecutor::needs_noise_model(params)
                    .then(|| estimate_l0_noise(key, &pixels, image.raw.wb_ref)),
                cfa,
                lut_loader: self.lut_loader.clone(),
            },
            Arc::clone(&self.cache),
        )?
        .with_profile_loader(Arc::clone(&self.profile_loader))
        .with_feature_analysis((*ready.analysis).clone())
        .with_face_set(Arc::clone(&ready.faces));
        executor.set_max_delta_l(session.max_delta_l());
        if let Some(service) = &self.service {
            executor.set_scene_masks(service.render_masks(&scene_digests(params)));
        }
        if params.wb.mode == WbMode::Auto {
            let color = executor
                .effective_color_source(params)?
                .unwrap_or_else(|| (*image.color).clone());
            let auto = seed_auto_wb(&ctx, &color, Some(&vignette), || {
                Ok::<_, ExecError>(&pyramid)
            })?;
            executor.set_auto_wb(Some(auto));
        }
        let mut seed = [0; 8];
        seed.copy_from_slice(&key[..8]);
        let req = PreviewRequest {
            params,
            map: &map,
            ctx: &ctx,
            session: session.id(),
            level: 0,
            quality: Quality::Settled,
            pyramid_gen: u64::from_le_bytes(seed),
            output: None,
            cancel,
        };
        run(&executor, &pixels, &pyramid, &req)
    }

    fn observe(
        &self,
        ready: &RetouchReady,
        session: &EditSession,
        params: &DevelopParams,
    ) -> Result<RetouchObservation, ExecError> {
        self.with_executor(ready, session, params, |executor, pixels, pyramid, req| {
            executor.observe_retouch(pixels, pyramid, req, FEATURE_CROP_W)
        })
    }

    fn pre_n15(
        &self,
        ready: &RetouchReady,
        session: &EditSession,
        params: &DevelopParams,
        level: u8,
    ) -> Result<(u32, u32, Arc<[f32]>), ExecError> {
        self.with_executor(ready, session, params, |executor, pixels, pyramid, req| {
            executor.render_pre_n15(pixels, pyramid, req, level)
        })
    }
}

impl SkinBackend for SessionRetouch {
    fn face_skin(&self, face: &Face) -> Option<SkinPlane> {
        self.ready()?.skin.get(&face.face_id).cloned()
    }

    fn measure(&self, params: &DevelopParams) -> Vec<SkinMetrics> {
        // Nothing to compare: skip the full-resolution demosaic on every slider edit.
        if params.retouch.layers.is_empty() {
            self.crops
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
            return Vec::new();
        }
        let observed = self
            .ready()
            .zip(self.session.upgrade())
            .and_then(
                |(ready, session)| match self.observe(&ready, &session, params) {
                    Ok(observed) if !session.closed.is_cancelled() => Some(observed),
                    Ok(_) | Err(ExecError::Cancelled) => None,
                    Err(_) => {
                        tracing::debug!(
                            session_id = session.id(),
                            "retouch observation unavailable"
                        );
                        None
                    }
                },
            )
            .unwrap_or_default();
        *self.crops.lock().unwrap_or_else(PoisonError::into_inner) = observed.features;
        observed.skin
    }

    fn feature_crop(
        &self,
        id: FaceId,
        _params: &DevelopParams,
        _face_width: f32,
    ) -> Option<FeatureCrop> {
        // Only the debounced metrics worker consumes this batch of observation crops.
        self.crops
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id)
    }

    fn feature_masks(&self) -> Option<Arc<MaskSet>> {
        Some(Arc::clone(&self.ready()?.analysis.masks))
    }

    fn blemish_key(&self, params: &DevelopParams) -> Option<[u8; 32]> {
        let ready = self.ready()?;
        let session = self.session.upgrade()?;
        let image = session.scene_image.get()?;
        let mut hash = blake3::Hasher::new();
        hash.update(image.fast_hash.as_bytes());
        hash.update(&ready.analysis.key);
        hash.update(&params_hash(params, PRE_N15_GROUPS));
        Some(*hash.finalize().as_bytes())
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn blemish_planes(&self, params: &DevelopParams, face: &Face) -> Option<BlemishPlanes> {
        let ready = self.ready()?;
        let session = self.session.upgrade()?;
        let map = session.preset_map(params)?;
        let masks = &ready.analysis.masks;
        let owner_index =
            u8::try_from(masks.faces.iter().position(|f| f.face_id == face.face_id)?).ok()?;
        let face_skin_plane = masks.plane(MaskClass::FaceSkin, Some(&face.face_id))?;
        let model = masks.models.first()?.clone();
        let capability = match masks.capability {
            Capability::Full => "full",
            Capability::Reduced | Capability::Basic => "lite",
            Capability::None => return None,
        }
        .to_owned();
        let (level, grid) = blemish_grid(
            face,
            [
                ready.faces.space.width_px_full,
                ready.faces.space.height_px_full,
            ],
        )?;
        let (src_w, src_h, src_rgb) = self.pre_n15(&ready, &session, params, level).ok()?;
        let oklab_work = OklabWork::new().ok()?;
        let mt0 = Mt0::new().ok()?;

        let face_skin_sampler = PlaneSampler::new(&face_skin_plane)?;
        let owner_sampler = masks.face_owner.as_ref().and_then(PlaneSampler::new);
        let protect_plane = masks.plane(MaskClass::Protect, Some(&face.face_id));
        let protect_sampler = protect_plane.as_deref().and_then(PlaneSampler::new);
        let left_eye_plane = masks.plane(MaskClass::UnderEyeL, Some(&face.face_id));
        let left_eye = left_eye_plane.as_deref().and_then(PlaneSampler::new);
        let right_eye_plane = masks.plane(MaskClass::UnderEyeR, Some(&face.face_id));
        let right_eye = right_eye_plane.as_deref().and_then(PlaneSampler::new);
        let hair_plane = masks.plane(MaskClass::Hair, None);
        let hair_sampler = hair_plane.as_deref().and_then(PlaneSampler::new);

        let count = (grid.size[0] as usize).checked_mul(grid.size[1] as usize)?;
        let mut oklab = Vec::with_capacity(count);
        let mut lab = Vec::with_capacity(count);
        let mut face_skin = Vec::with_capacity(count);
        let mut face_owner = Vec::with_capacity(count);
        let mut protect = Vec::with_capacity(count);
        let mut under_eye_l = Vec::with_capacity(count);
        let mut under_eye_r = Vec::with_capacity(count);
        let mut hair = hair_sampler.as_ref().map(|_| Vec::with_capacity(count));

        let scale_x = f64::from(src_w) / f64::from(map.src_size.0.max(1));
        let scale_y = f64::from(src_h) / f64::from(map.src_size.1.max(1));
        for row in 0..grid.size[1] {
            let norm_y = (grid.origin[1] as f32 + row as f32 + 0.5) / grid.frame_size[1] as f32;
            for col in 0..grid.size[0] {
                let norm_x = (grid.origin[0] as f32 + col as f32 + 0.5) / grid.frame_size[0] as f32;
                let rgb = map
                    .oriented_to_source([f64::from(norm_x), f64::from(norm_y)])
                    .map_or([0.0; 3], |[sx_l0, sy_l0]| {
                        let sx = ((sx_l0 * scale_x) as u32).min(src_w - 1);
                        let sy = ((sy_l0 * scale_y) as u32).min(src_h - 1);
                        let idx = (sy as usize * src_w as usize + sx as usize) * 3;
                        [src_rgb[idx], src_rgb[idx + 1], src_rgb[idx + 2]]
                    });
                oklab.push(oklab_work.from_work(rgb.map(f64::from)).map(|c| c as f32));
                lab.push(mt0.lab(rgb, 1.0));

                let skin = face_skin_sampler.bilinear(norm_x, norm_y);
                face_skin.push(skin);
                face_owner.push(match &owner_sampler {
                    Some(sampler) => sampler.nearest(norm_x, norm_y, 255),
                    None if skin > 0 => owner_index,
                    None => 255,
                });
                protect.push(
                    protect_sampler
                        .as_ref()
                        .map_or(0, |s| s.bilinear(norm_x, norm_y)),
                );
                under_eye_l.push(left_eye.as_ref().map_or(0, |s| s.bilinear(norm_x, norm_y)));
                under_eye_r.push(right_eye.as_ref().map_or(0, |s| s.bilinear(norm_x, norm_y)));
                if let (Some(buf), Some(sampler)) = (&mut hair, &hair_sampler) {
                    buf.push(sampler.bilinear(norm_x, norm_y));
                }
            }
        }
        Some(BlemishPlanes {
            grid,
            owner_index,
            oklab,
            lab,
            face_skin,
            face_owner,
            protect,
            under_eye_l,
            under_eye_r,
            hair,
            low_confidence: face_skin_plane.low_confidence,
            model,
            capability,
        })
    }

    fn skin_area(&self, face_id: &str) -> Option<f32> {
        let id = parse_face_id(face_id)?;
        self.ready()?.skin_area.get(&id).copied()
    }

    fn liquify_faces(&self) -> Option<Arc<FaceSet>> {
        Some(Arc::clone(&self.ready()?.faces))
    }

    fn liquify_lines(&self) -> Option<LiquifyLineData> {
        Some(self.ready()?.lines.clone())
    }

    fn liquify_image_size(&self) -> Option<(u32, u32)> {
        if let Some(ready) = self.ready() {
            return Some((ready.lines.w, ready.lines.h));
        }
        let session = self.session.upgrade()?;
        let source = session.source_frame()?;
        let (w, h) = source.size;
        let params = session.store();
        let oriented = Orientation::of_image(&params.get().geometry, source.exif);
        Some(if oriented.swaps_axes() {
            (h, w)
        } else {
            (w, h)
        })
    }
}

impl RetouchReady {
    fn new(faces: Arc<FaceSet>, input: RetouchInput) -> Self {
        let RetouchInput {
            image,
            map,
            parsing,
        } = input;
        let skin = faces.faces.iter().filter_map(|face| {
            let masks = &parsing.masks;
            let plane = masks.plane(MaskClass::FaceSkin, Some(&face.face_id))?;
            let model = masks.models.first()?;
            let capability = match masks.capability {
                Capability::Full => "full",
                Capability::Reduced | Capability::Basic => "lite",
                Capability::None => return None,
            };
            plane.data.iter().any(|&alpha| alpha > 0).then(|| (face.face_id, SkinPlane {
                low_confidence: plane.low_confidence,
                ai: json!({"task": "face_parts", "classes": ["face_skin"], "model": model, "capability": capability}),
            }))
        }).collect();
        #[allow(clippy::cast_possible_truncation)]
        let skin_area = {
            let full_area =
                f64::from(faces.space.width_px_full) * f64::from(faces.space.height_px_full);
            faces
                .faces
                .iter()
                .filter_map(|face| {
                    if !face.face_w_px.is_finite() || face.face_w_px <= 0.0 {
                        return None;
                    }
                    let plane = parsing
                        .masks
                        .plane(MaskClass::FaceSkin, Some(&face.face_id))?;
                    let [[a, b, _], [c, d, _]] = plane.to_analysis.m.map(|row| row.map(f64::from));
                    let support: f64 = plane
                        .data
                        .iter()
                        .map(|&alpha| f64::from(alpha) / 255.0)
                        .sum();
                    let area_wf2 = ((a * d - b * c).abs() * support * full_area)
                        / f64::from(face.face_w_px).powi(2);
                    (area_wf2.is_finite() && area_wf2 > 0.0)
                        .then_some((face.face_id, area_wf2 as f32))
                })
                .collect()
        };
        let lines = background_lines(&image, &faces, &parsing.masks);
        let size = [map.src_size.0, map.src_size.1];
        let features = faces
            .faces
            .iter()
            .filter_map(|face| feature_face(face, &map, size))
            .collect();
        let guide = Arc::new(AnalysisGuide {
            image,
            coords: Arc::clone(&map),
        });
        let analysis = Arc::new(parsing.into_feature_analysis(size, map, guide, features));
        Self {
            faces,
            analysis,
            skin,
            skin_area,
            lines,
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn blemish_grid(face: &Face, full_size: [u32; 2]) -> Option<(u8, FaceGrid)> {
    if !face.face_w_px.is_finite() || face.face_w_px <= 0.0 {
        return None;
    }
    let level = measurement_level(face.face_w_px).min(4) as u8;
    let step = 1u32 << level;
    let frame_size = [
        full_size[0].div_ceil(step).max(1),
        full_size[1].div_ceil(step).max(1),
    ];
    let face_width = face.face_w_px / step as f32;
    let pad = 0.25 * face.bbox.w.max(face.bbox.h);
    let x0 = ((face.bbox.x - pad).clamp(0.0, 1.0) * frame_size[0] as f32).floor() as u32;
    let y0 = ((face.bbox.y - pad).clamp(0.0, 1.0) * frame_size[1] as f32).floor() as u32;
    let x1 = (((face.bbox.x + face.bbox.w + pad).clamp(0.0, 1.0) * frame_size[0] as f32).ceil()
        as u32)
        .min(frame_size[0]);
    let y1 = (((face.bbox.y + face.bbox.h + pad).clamp(0.0, 1.0) * frame_size[1] as f32).ceil()
        as u32)
        .min(frame_size[1]);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((
        level,
        FaceGrid {
            origin: [x0, y0],
            size: [x1 - x0, y1 - y0],
            frame_size,
            face_width,
        },
    ))
}

struct PlaneSampler<'a> {
    plane: &'a MaskPlane,
    inv: [[f32; 3]; 2],
}

impl<'a> PlaneSampler<'a> {
    fn new(plane: &'a MaskPlane) -> Option<Self> {
        if plane.w == 0
            || plane.h == 0
            || plane.data.len() != (plane.w as usize) * (plane.h as usize)
        {
            return None;
        }
        Some(Self {
            plane,
            inv: invert_affine(&plane.to_analysis)?,
        })
    }

    fn coords(&self, norm_x: f32, norm_y: f32) -> (f32, f32) {
        let [m00, m01, tx] = self.inv[0];
        let [m10, m11, ty] = self.inv[1];
        (
            m00 * norm_x + m01 * norm_y + tx - 0.5,
            m10 * norm_x + m11 * norm_y + ty - 0.5,
        )
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn nearest(&self, norm_x: f32, norm_y: f32, outside: u8) -> u8 {
        let (px, py) = self.coords(norm_x, norm_y);
        let xi = px.round() as i64;
        let yi = py.round() as i64;
        if xi < 0 || yi < 0 || xi >= i64::from(self.plane.w) || yi >= i64::from(self.plane.h) {
            return outside;
        }
        self.plane.data[(yi as usize) * (self.plane.w as usize) + (xi as usize)]
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn bilinear(&self, norm_x: f32, norm_y: f32) -> u8 {
        let (px, py) = self.coords(norm_x, norm_y);
        if px < -0.5
            || py < -0.5
            || px > self.plane.w as f32 - 0.5
            || py > self.plane.h as f32 - 0.5
        {
            return 0;
        }
        let cx = px.clamp(0.0, (self.plane.w - 1) as f32);
        let cy = py.clamp(0.0, (self.plane.h - 1) as f32);
        let x0 = cx.floor() as u32;
        let y0 = cy.floor() as u32;
        let x1 = (x0 + 1).min(self.plane.w - 1);
        let y1 = (y0 + 1).min(self.plane.h - 1);
        let fx = cx - x0 as f32;
        let fy = cy - y0 as f32;
        let stride = self.plane.w as usize;
        let p00 = f32::from(self.plane.data[y0 as usize * stride + x0 as usize]);
        let p10 = f32::from(self.plane.data[y0 as usize * stride + x1 as usize]);
        let p01 = f32::from(self.plane.data[y1 as usize * stride + x0 as usize]);
        let p11 = f32::from(self.plane.data[y1 as usize * stride + x1 as usize]);
        let top = p00 + (p10 - p00) * fx;
        let bot = p01 + (p11 - p01) * fx;
        (top + (bot - top) * fy).round().clamp(0.0, 255.0) as u8
    }
}

fn invert_affine(affine: &Affine2) -> Option<[[f32; 3]; 2]> {
    let [[a, b, tx], [c, d, ty]] = affine.m;
    let det = a * d - b * c;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let ia = d * inv;
    let ib = -b * inv;
    let ic = -c * inv;
    let id = a * inv;
    Some([
        [ia, ib, -(ia * tx + ib * ty)],
        [ic, id, -(ic * tx + id * ty)],
    ])
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn feature_face(face: &Face, coords: &GeomMap, size: [u32; 2]) -> Option<FeatureFace> {
    let landmarks = face.landmarks.as_ref()?;
    let point = |index: u16| {
        let p = landmarks[usize::from(index)];
        coords
            .oriented_to_source([f64::from(p.x), f64::from(p.y)])
            .map(|xy| xy.map(|v| v as f32))
    };
    let iris = |center, ring: &[u16]| {
        let [cx, cy] = point(center)?;
        let radii = ring
            .iter()
            .filter_map(|&i| point(i))
            .map(|[x, y]| (x - cx).hypot(y - cy));
        let radius = radii.sum::<f32>() / ring.len() as f32;
        (radius > 0.0).then_some(IrisCircle { cx, cy, radius })
    };
    Some(FeatureFace {
        id: face.face_id,
        source_roi: face_canonical_roi(face, coords, size),
        iod_px: face.iod_px,
        irises: [
            iris(regions::IRIS_LEFT_CENTER, regions::IRIS_LEFT_RING),
            iris(regions::IRIS_RIGHT_CENTER, regions::IRIS_RIGHT_RING),
        ]
        .into_iter()
        .flatten()
        .collect(),
        lips_outer: regions::LIPS_OUTER
            .iter()
            .map(|&i| point(i))
            .collect::<Option<_>>()
            .unwrap_or_default(),
    })
}

fn background_lines(image: &AnalysisImage, faces: &FaceSet, masks: &MaskSet) -> LiquifyLineData {
    let (w, h) = (image.w, image.h);
    let geometry: Vec<_> = faces
        .faces
        .iter()
        .filter_map(|face| {
            let points: Vec<_> = face
                .landmarks
                .as_ref()?
                .iter()
                .map(|p| V2::new(f64::from(p.x) * f64::from(w), f64::from(p.y) * f64::from(h)))
                .collect();
            Some((FaceFrame::new(&points).ok()?, points))
        })
        .collect();
    let geometry: Vec<_> = geometry
        .iter()
        .map(|(frame, points)| (frame, points.as_slice()))
        .collect();
    let person_excl = build_person_exclusion(Some(masks), &geometry, w, h);
    let luma: Vec<_> = image
        .rgb8
        .chunks_exact(3)
        .map(|p| {
            (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) / 255.0
        })
        .collect();
    let scale =
        f64::from(image.space.width_px_full.max(image.space.height_px_full)) / f64::from(w.max(h));
    let min_len = min_line_length(
        faces
            .faces
            .last()
            .map_or(0.0, |face| f64::from(face.face_w_px))
            / scale,
    );
    let segments = detect_lines(&luma, w, h, &person_excl, min_len);
    LiquifyLineData {
        lines: Arc::new(LineSet {
            segments,
            analysis_to_export: scale,
        }),
        person_excl,
        w,
        h,
    }
}

/// Samples the neutral A01 guide in S without retaining the RAW or its L0 pyramid for export.
struct AnalysisGuide {
    image: AnalysisImage,
    coords: Arc<GeomMap>,
}

impl GuideSource for AnalysisGuide {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        let mut guide = Vec::with_capacity(region.w as usize * region.h as usize);
        let [img_w, img_h] = [self.image.w, self.image.h];
        for row in region.y..region.y + region.h {
            for col in region.x..region.x + region.w {
                let [norm_x, norm_y] = self
                    .coords
                    .s_to_o(region.level, [col as f32 + 0.5, row as f32 + 0.5]);
                let px = ((norm_x * img_w as f32) as u32).min(img_w - 1);
                let py = ((norm_y * img_h as f32) as u32).min(img_h - 1);
                let offset = (py as usize * img_w as usize + px as usize) * 3;
                let rgb = [
                    self.image.rgb8[offset],
                    self.image.rgb8[offset + 1],
                    self.image.rgb8[offset + 2],
                ];
                guide.push(srgb8_to_oklab(rgb));
            }
        }
        Ok(guide)
    }
}
