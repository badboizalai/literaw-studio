//! Local A01/A02 inputs and the A05 result store used by Develop and export.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use literaw_ai::backend::OrtBackend;
use literaw_ai::cache::AiResultCache;
use literaw_ai::face::{
    Affine2, AnalysisImage, AnalysisSource, FaceError, FaceOptions, FacePipeline, FaceSet,
};
use literaw_ai::parsing::{MaskSet, PersonSegmenter, SelfieSegmenter};
use literaw_ai::provider::{HealthFile, ProviderPrefs, ProviderSelector, UserProviderPref, dxgi};
use literaw_ai::registry::ModelRegistry;
use literaw_ai::runtime::{AiError, BlocklistRule, InferenceBackend, Precision, ResolvedModel};
use literaw_ai::service::{Host, InferenceService, Priority, fallback::RuntimeChanged};
use literaw_core::analysis::PyramidSource;
use literaw_core::analysis::parsing::{
    PersonParsingOutput, PersonParsingPipeline, run_person_parsing,
};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::{GeomMap, VignetteParamsGpu};
use literaw_core::graph::develop::{analysis_lens_hash, demosaic_l0};
use literaw_core::graph::{AiCachePort, NodeId, Quality, analysis_ctx_hash, default_registry};
use literaw_core::nodes::color_base::{ColorBaseSource, color_base_px};
use literaw_core::nodes::demosaic::{DemosaicNode, DemosaicSource};
use literaw_core::optics::{ExifLensQuery, resolve::ImageLens};
use literaw_core::params::DevelopParams;
use literaw_core::params::mask::{AiRef, Mask, Shape};
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use literaw_core::settings::{AiProvider, SettingsStore};
use tauri::{AppHandle, Manager, Runtime};
use tokio_util::sync::CancellationToken;

use super::{edit_session::EditSession, lens_db::LensDbHandle};
use crate::ipc::ai::{AiState, ipc_error};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::emit_checked;
use crate::ipc::jobs::JobRegistry;
use crate::ipc::mask_ai::{
    SceneSegInput, lookup_cached_scene, parse_error_to_ipc, regenerate_scene_mask_job,
    runtime_changed_event, scene_digest,
};
use crate::ipc::retouch_faces::{FaceIpcState, face_error_to_ipc};
use literaw_core::analysis::seg::{CLASSIC_SKY_IMPL_VERSION, SegTask};

/// The desktop and the Tauri integration fixture mount this same service.
pub struct SceneSegState {
    cache: Arc<AiResultCache>,
    runtime: Mutex<Option<Arc<InferenceService>>>,
    host: SceneRuntime,
}

/// # Errors
/// The local AI result cache could not be opened.
pub fn mount_scene_masks<R: Runtime>(
    app: &AppHandle<R>,
    ai: &AiState,
    cache_dir: &Path,
    ort_library: PathBuf,
) -> Result<(), IpcError> {
    app.manage(Arc::new(FaceIpcState::default()));
    let cache = AiResultCache::open(
        cache_dir.join("ai"),
        cache_dir.join("index.db"),
        ai.cache_max_bytes(),
    )
    .map_err(|e| ipc_error(&e, ""))?;
    let handle = app.clone();
    app.manage(Arc::new(SceneSegState {
        cache: Arc::new(cache),
        runtime: Mutex::default(),
        host: SceneRuntime {
            registry: Arc::clone(ai.registry()),
            settings: Arc::clone(app.state::<Arc<SettingsStore>>().inner()),
            ort_library,
            health: ai.health_path(),
            emit: Arc::new(move |change| {
                if let Err(e) = emit_checked(&handle, &runtime_changed_event(&change)) {
                    tracing::warn!(error = %e, "ai runtime event not sent");
                }
            }),
        },
    }));
    Ok(())
}

#[derive(Clone)]
struct SceneRuntime {
    registry: Arc<ModelRegistry>,
    settings: Arc<SettingsStore>,
    ort_library: PathBuf,
    health: PathBuf,
    emit: Arc<dyn Fn(RuntimeChanged) + Send + Sync>,
}

impl Host for SceneRuntime {
    fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError> {
        Ok(Box::new(OrtBackend::new(self.ort_library.clone())))
    }

    fn selector(&self) -> ProviderSelector {
        ProviderSelector::new(dxgi::adapters(), HealthFile::open(self.health.clone()))
    }

    fn resolve(&self, model_id: &str, prefer: Precision) -> Result<ResolvedModel, AiError> {
        self.registry.resolve(model_id, prefer)
    }

    fn prefs(&self) -> ProviderPrefs {
        let settings = self.settings.get();
        let pref = match settings.ai.provider {
            AiProvider::Auto => UserProviderPref::Auto,
            AiProvider::Cpu => UserProviderPref::Cpu,
            AiProvider::Gpu => UserProviderPref::Gpu,
        };
        let adapter = if settings.ai.adapter == "follow_pipeline" {
            &settings.gpu.adapter
        } else {
            &settings.ai.adapter
        };
        let adapter_luid = dxgi::adapters()
            .iter()
            .find(|a| a.luid_hash() == *adapter)
            .map(|a| a.luid);
        ProviderPrefs {
            pref,
            adapter_luid,
            force_fp32: true,
        }
    }

    fn blocklist(&self) -> Vec<BlocklistRule> {
        self.registry.blocklist()
    }

    fn runtime_changed(&self, event: RuntimeChanged) {
        (self.emit)(event);
    }
}

impl SceneSegState {
    fn runtime(&self) -> Result<Arc<InferenceService>, IpcError> {
        let mut slot = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(runtime) = &*slot {
            return Ok(Arc::clone(runtime));
        }
        let runtime =
            Arc::new(InferenceService::new(self.host.clone()).map_err(|e| ipc_error(&e, ""))?);
        *slot = Some(Arc::clone(&runtime));
        Ok(runtime)
    }

    pub(super) fn analyze_retouch(
        &self,
        session: &EditSession,
        group_mode: bool,
        cancel: &CancellationToken,
    ) -> Result<(Arc<FaceSet>, Option<RetouchInput>), IpcError> {
        let image = session.scene_image.wait(cancel)?;
        let mut params = session.store().get().clone();
        params.ai.face.group_mode = group_mode;
        let source = image.source(&params);
        let runtime = self.runtime()?;
        let faces = FacePipeline::from_registry(
            Arc::clone(&runtime),
            Arc::clone(&self.host.registry),
            Priority::Interactive,
            Some(Arc::clone(&self.cache)),
        )
        .analyze_with_ctx(&source, &source.ctx_hash, &face_options(&params), cancel)
        .map_err(|err| face_error_to_ipc(&err))?
        .0;
        let faces = Arc::new(faces);
        if faces.faces.is_empty() {
            return Ok((faces, None));
        }
        let analysis = source
            .analysis_image(literaw_core::graph::ANALYSIS_LONG_EDGE, cancel)
            .map_err(|err| face_error_to_ipc(&err))?;
        let parser = PersonParsingPipeline::from_registry(
            runtime,
            Arc::clone(&self.host.registry),
            Priority::Interactive,
        );
        let parsing = run_person_parsing(
            &source,
            &analysis,
            &faces,
            &parser,
            &params,
            self.cache.as_ref(),
            cancel,
        )
        .map_err(|error| parse_error_to_ipc(&error))?;
        Ok((
            faces,
            Some(RetouchInput {
                image: analysis,
                map: Arc::new(source.map),
                parsing,
            }),
        ))
    }

    pub(crate) fn cached_result(&self, session: &EditSession, task: SegTask) -> Option<MaskSet> {
        let image = session.scene_image.get()?;
        let params = session.store().get().clone();
        let source = image.source(&params);
        let ctx = source.ctx_hash;
        let input = if task == SegTask::Sky {
            self.sky_input(source)
        } else {
            let runtime = self.runtime.try_lock().ok()?.as_ref().cloned()?;
            let segmenter = self.segmenter(&runtime, Priority::Interactive).ok();
            if task == SegTask::Person && segmenter.is_none() {
                return None;
            }
            let faces = FacePipeline::from_registry(
                runtime,
                Arc::clone(&self.host.registry),
                Priority::Interactive,
                Some(Arc::clone(&self.cache)),
            )
            .cached(&ctx, &face_options(&params))
            .ok()
            .flatten();
            // An A02 miss may replace an earlier result computed with no A02.
            let faces = Some(Arc::new(faces?));
            SceneSegInput {
                source: Arc::new(source),
                faces,
                segmenter,
                cache: self.cache.clone(),
                ctx_hash: Some(ctx),
            }
        };
        lookup_cached_scene(&input, task, &params)
    }

    fn sky_input(&self, source: SceneSource) -> SceneSegInput {
        SceneSegInput {
            ctx_hash: Some(source.ctx_hash),
            source: Arc::new(source),
            faces: None,
            segmenter: None,
            cache: self.cache.clone(),
        }
    }

    pub(crate) fn load_input(
        &self,
        session: &EditSession,
        task: SegTask,
        priority: Priority,
        cancel: &CancellationToken,
    ) -> Result<SceneSegInput, IpcError> {
        let image = session.scene_image.wait(cancel)?;
        let params = session.store().get().clone();
        let source = image.source(&params);
        if task == SegTask::Sky {
            return Ok(self.sky_input(source));
        }
        let runtime = self.runtime()?;
        let segmenter = self.segmenter(&runtime, priority);
        let (segmenter, segmenter_error) = match segmenter {
            Ok(segmenter) => (Some(segmenter), None),
            Err(error) if task == SegTask::Person => return Err(error),
            Err(error) => (None, Some(error)),
        };
        let faces = FacePipeline::from_registry(
            runtime,
            Arc::clone(&self.host.registry),
            priority,
            Some(Arc::clone(&self.cache)),
        )
        .analyze_with_ctx(&source, &source.ctx_hash, &face_options(&params), cancel);
        let faces = match faces {
            Ok((faces, _)) if faces.faces.is_empty() || segmenter_error.is_none() => {
                Some(Arc::new(faces))
            }
            Ok(_) => {
                return Err(segmenter_error.unwrap_or_else(|| IpcError::new(ErrorCode::AiFailed)));
            }
            Err(error) if cancel.is_cancelled() => return Err(face_error_to_ipc(&error)),
            Err(_) if segmenter_error.is_some() => {
                return Err(segmenter_error.unwrap_or_else(|| IpcError::new(ErrorCode::AiFailed)));
            }
            Err(_) => None,
        };
        Ok(SceneSegInput {
            ctx_hash: Some(source.ctx_hash),
            source: Arc::new(source),
            faces,
            segmenter,
            cache: self.cache.clone(),
        })
    }

    fn segmenter(
        &self,
        runtime: &Arc<InferenceService>,
        priority: Priority,
    ) -> Result<(Arc<dyn PersonSegmenter>, String), IpcError> {
        let id = SelfieSegmenter::MODEL_ID;
        let model = self
            .host
            .resolve(id, Precision::Fp32)
            .map_err(|e| ipc_error(&e, id))?;
        let adapter = SelfieSegmenter::new(Arc::clone(runtime), &model.entry, priority)
            .map_err(|_| IpcError::new(ErrorCode::ModelIntegrity).with_param("modelId", id))?;
        Ok((Arc::new(adapter), model.entry.version.clone()))
    }

    pub(super) fn context(session: &EditSession) -> Option<([u8; 32], [u8; 32])> {
        let image = session.scene_image.get()?;
        let params = session.store();
        Some((
            image.source(params.get()).ctx_hash,
            literaw_core::params::params_hash(params.get(), &["ai.face"]),
        ))
    }

    pub(super) fn regenerate(self: &Arc<Self>, session: &Arc<EditSession>, jobs: &JobRegistry) {
        let masks = session.store().get().masks.clone();
        for mask in masks {
            let (Some(id), Ok(ai)) = (
                mask["id"].as_str(),
                serde_json::from_value::<AiRef>(mask["ai"].clone()),
            ) else {
                continue;
            };
            let task = match ai.task.as_str() {
                "sky" => SegTask::Sky,
                "subject" => SegTask::Subject,
                "person" if ai.classes.as_slice() == ["person"] => SegTask::Person,
                _ => continue,
            };
            if task == SegTask::Sky
                && ai.model == format!("classic@{CLASSIC_SKY_IMPL_VERSION}")
                && self.cached_result(session, task).is_some_and(|set| {
                    ai.maskset_hash.as_ref().is_some_and(|digest| {
                        scene_digest(digest)
                            .is_some_and(|key| blake3::hash(&set.to_bytes()).as_bytes() == &key.0)
                            && self.load_mask(digest).is_some()
                    })
                })
            {
                continue;
            }
            let service = Arc::clone(self);
            let target = Arc::clone(session);
            if let Err(e) =
                regenerate_scene_mask_job(Arc::clone(session), jobs, id.to_owned(), move |cancel| {
                    service.load_input(&target, task, Priority::Background, cancel)
                })
            {
                tracing::warn!(
                    code = e.code.as_str(),
                    "scene mask regeneration not started"
                );
            }
        }
    }

    pub(crate) fn cache(&self) -> &AiResultCache {
        &self.cache
    }

    fn load_mask(&self, digest: &str) -> Option<Arc<MaskSet>> {
        let key = scene_digest(digest)?;
        let bytes = self.cache.get(&key)?;
        if blake3::hash(&bytes).as_bytes() != &key.0 {
            return None;
        }
        MaskSet::from_bytes(&bytes).ok().map(Arc::new)
    }

    /// Only the referenced scene planes are retained for a render snapshot.
    pub(crate) fn render_masks(&self, digests: &[String]) -> HashMap<String, Arc<MaskSet>> {
        digests
            .iter()
            .filter_map(|id| self.load_mask(id).map(|set| (id.clone(), set)))
            .collect()
    }
}

pub(crate) fn scene_digests(params: &DevelopParams) -> Vec<String> {
    let mut digests: Vec<_> = params
        .masks
        .iter()
        .filter_map(|mask| serde_json::from_value::<Mask>(mask.clone()).ok())
        .flat_map(|mask| {
            std::iter::once(mask.base).chain(mask.components.into_iter().map(|c| c.shape))
        })
        .filter_map(|shape| match shape {
            Shape::Ai { ai, .. } if matches!(ai.task.as_str(), "sky" | "subject" | "person") => {
                ai.maskset_hash
            }
            _ => None,
        })
        .collect();
    digests.sort_unstable();
    digests.dedup();
    digests
}

fn face_options(params: &DevelopParams) -> FaceOptions {
    FaceOptions {
        group_mode: params.ai.face.group_mode,
        max_landmark_faces: u8::try_from(params.ai.face.max_landmark_faces).unwrap_or(16),
        ..FaceOptions::default()
    }
}

#[derive(Default)]
pub(super) struct SceneImageSlot {
    ready: Mutex<Option<Result<Arc<SceneImage>, IpcError>>>,
    wake: Condvar,
}

impl SceneImageSlot {
    pub(super) fn finish(&self, image: Result<Arc<SceneImage>, IpcError>) {
        *self.ready.lock().unwrap_or_else(PoisonError::into_inner) = Some(image);
        self.wake.notify_all();
    }

    pub(super) fn get(&self) -> Option<Arc<SceneImage>> {
        self.ready
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()?
            .as_ref()
            .ok()
            .cloned()
    }

    fn wait(&self, cancel: &CancellationToken) -> Result<Arc<SceneImage>, IpcError> {
        let mut ready = self.ready.lock().unwrap_or_else(PoisonError::into_inner);
        while ready.is_none() && !cancel.is_cancelled() {
            ready = self
                .wake
                .wait_timeout(ready, Duration::from_millis(20))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        if cancel.is_cancelled() {
            return Err(IpcError::new(ErrorCode::Cancelled));
        }
        ready
            .as_ref()
            .cloned()
            .unwrap_or_else(|| Err(IpcError::new(ErrorCode::Cancelled)))
    }
}

pub(super) struct RetouchInput {
    pub image: AnalysisImage,
    pub map: Arc<GeomMap>,
    pub parsing: PersonParsingOutput,
}

pub(super) struct SceneImage {
    pub raw: Arc<DemosaicSource>,
    pub color: Arc<ColorBaseSource>,
    pub lens_db: LensDbHandle,
    pub shot: ExifLensQuery,
    pub fast_hash: String,
    pub exif: u8,
}

impl SceneImage {
    fn source(self: &Arc<Self>, params: &DevelopParams) -> SceneSource {
        let size = (self.raw.width, self.raw.height);
        let frame = SourceFrame {
            size,
            exif: self.exif,
            focal_35mm: self.shot.focal35_mm,
        };
        let lens =
            ImageLens::new(self.lens_db.get(), self.shot.clone()).resolve(&params.lens, size);
        let map = GeomMap::of_image(&params.geometry, &frame, lens);
        let lens_hash = analysis_lens_hash(&map);
        let orientation = (1..=8)
            .find(|&i| literaw_core::geom::Orientation::from_exif(i) == map.orient)
            .unwrap_or(self.exif);
        let ctx_hash = default_registry()
            .get(NodeId("A01"))
            .map_or([0; 32], |a01| {
                analysis_ctx_hash(a01, &self.fast_hash, orientation, &lens_hash)
            });
        SceneSource {
            image: Arc::clone(self),
            map,
            lens_hash,
            ctx_hash,
            pixels: OnceLock::new(),
            analysis: OnceLock::new(),
        }
    }
}

struct SceneSource {
    image: Arc<SceneImage>,
    map: GeomMap,
    lens_hash: [u8; 32],
    ctx_hash: [u8; 32],
    pixels: OnceLock<(LinearImage, PreviewPyramid)>,
    analysis: OnceLock<AnalysisImage>,
}

impl SceneSource {
    fn source(&self, cancel: &CancellationToken) -> Result<PyramidSource<'_>, FaceError> {
        let (l0, pyramid) = if let Some(pixels) = self.pixels.get() {
            pixels
        } else {
            let params = DevelopParams::default();
            let vignette = VignetteParamsGpu::of_lens(self.map.lens.as_ref(), self.map.src_size);
            let node =
                DemosaicNode::after_open(Arc::clone(&self.image.raw)).with_vignette(vignette);
            let mut l0 = demosaic_l0(&node, &params, Quality::Settled, 0, cancel).map_err(|e| {
                if cancel.is_cancelled() {
                    FaceError::Cancelled
                } else {
                    FaceError::Source(e.to_string())
                }
            })?;
            let color = self
                .image
                .color
                .resolve(&params)
                .map_err(|e| FaceError::Source(e.to_string()))?;
            for row in l0.data.chunks_mut(l0.w as usize) {
                if cancel.is_cancelled() {
                    return Err(FaceError::Cancelled);
                }
                for p in row {
                    let [r, g, b] = color_base_px([p[0], p[1], p[2]], &color);
                    *p = [r, g, b, p[3]];
                }
            }
            let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
            pyramid
                .build_from(0, &l0)
                .map_err(|e| FaceError::Source(e.to_string()))?;
            self.pixels.get_or_init(|| (l0, pyramid))
        };
        PyramidSource::new(
            pyramid,
            Some(l0),
            &self.map,
            &self.image.fast_hash,
            self.lens_hash,
        )
    }
}

impl AnalysisSource for SceneSource {
    fn analysis_image(
        &self,
        long_edge: u32,
        cancel: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError> {
        if long_edge != literaw_core::graph::ANALYSIS_LONG_EDGE {
            return self.source(cancel)?.analysis_image(long_edge, cancel);
        }
        let image = if let Some(image) = self.analysis.get() {
            image
        } else {
            let image = self.source(cancel)?.analysis_image(long_edge, cancel)?;
            self.analysis.get_or_init(|| image)
        };
        Ok(AnalysisImage {
            w: image.w,
            h: image.h,
            rgb8: image.rgb8.clone(),
            space: image.space,
            exposure_gain: image.exposure_gain,
            ctx_hash: image.ctx_hash,
        })
    }

    fn sample_affine(
        &self,
        m: &Affine2,
        w: u32,
        h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        self.source(cancel)?.sample_affine(m, w, h, cancel)
    }
}
