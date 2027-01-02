//! Develop's A02/A03 snapshot and the session consumers of the resulting A04 inputs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use literaw_ai::face::{AnalysisImage, Face, FaceId, FaceSet, regions};
use literaw_ai::parsing::{Capability, MaskClass, MaskSet};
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
use literaw_core::pyramid::PreviewPyramid;
use literaw_core::stats::awb::seed_auto_wb;
use literaw_raw::{LibRawDecoder, RawDecoder};
use literaw_retouch::features::{eye::IrisCircle, metrics::FeatureCrop};
use literaw_retouch::liquify::{
    FaceFrame, LineSet, V2, build_person_exclusion, detect_lines, min_line_length,
};
use literaw_retouch::skin::metrics::SkinMetrics;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::{FEATURE_CROP_W, LiquifyLineData, SkinBackend, SkinPlane, SkinState};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::retouch_faces::{FaceIpcState, RetouchAnalysisStore};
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
                *self.metrics() = Default::default();
                self.liquify_strokes().clear();
            }
        }
    }

    pub(crate) fn close_retouch(&self, sid: &str) {
        if let Some(state) = self.production.get().and_then(|r| r.state.upgrade()) {
            state.unregister(sid);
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
            *session.skin.metrics() = Default::default();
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
    fn observe(
        &self,
        ready: &RetouchReady,
        session: &EditSession,
        params: &DevelopParams,
    ) -> Result<RetouchObservation, ExecError> {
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
        executor.observe_retouch(&pixels, &pyramid, &req, FEATURE_CROP_W)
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
            lines,
        }
    }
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
        let [w, h] = [self.image.w, self.image.h];
        for y in region.y..region.y + region.h {
            for x in region.x..region.x + region.w {
                let [u, v] = self
                    .coords
                    .s_to_o(region.level, [x as f32 + 0.5, y as f32 + 0.5]);
                let x = ((u * w as f32) as u32).min(w - 1);
                let y = ((v * h as f32) as u32).min(h - 1);
                let i = (y as usize * w as usize + x as usize) * 3;
                let rgb = [
                    self.image.rgb8[i],
                    self.image.rgb8[i + 1],
                    self.image.rgb8[i + 2],
                ];
                guide.push(srgb8_to_oklab(rgb));
            }
        }
        Ok(guide)
    }
}
