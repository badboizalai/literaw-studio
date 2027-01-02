//! The production [`ExportRenderer`] (SPEC-P12 T-P12-11): LibRaw decode, full-size N04, then the
//! Develop executor of the preview behind [`TileExporter`] (CHG-0085).

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use literaw_core::compare::SourceFrame;
use literaw_core::export::{
    ExportRender, ExportSource, ExportStats, PyrError, RowSink, TileExporter,
};
use literaw_core::geom::{GeomMap, VignetteParamsGpu};
use literaw_core::graph::develop::{demosaic_l0, demosaic_l0_gpu, demosaic_seed_key};
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, ExecError, LutLoader,
    MemoryNodeCache, Quality, RenderCtx, SourceColor,
};
use literaw_core::memory::DegradeStep;
use literaw_core::nodes::color_base::{ColorBaseSource, ProfileLoader, ResolvedProfile};
use literaw_core::nodes::demosaic::{CfaKind, DemosaicNode, DemosaicSource};
use literaw_core::nodes::denoise::noise_model::estimate_l0_noise;
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::nodes::output_sharpen::{
    OutputSharpenAmount, OutputSharpenConfig, OutputSharpenFor, OutputSharpenTilePost,
    apply_export_resize,
};
use literaw_core::nodes::wb::WbResolved;
use literaw_core::optics::TcaModel;
use literaw_core::optics::autoca::estimate_tca_seed;
use literaw_core::optics::resolve::ImageLens;
use literaw_core::params::{DevelopParams, WbMode};
use literaw_core::pyramid::build::{build_from_mosaic, build_from_mosaic_with_vignette};
use literaw_core::pyramid::level::GpuTier;
use literaw_core::raw::RawSource;
use literaw_core::settings::SettingsStore;
use literaw_core::stats::awb::seed_auto_wb;
use literaw_core::tiles::choose_tile_size;
use literaw_gpu::develop::DevelopGpu;
use literaw_gpu::nodes::demosaic::wgpu;
use literaw_gpu::selftest::{SelftestConfig, acquire_adapter};
use literaw_io::export::metadata::{SourceMeta, read_exif};
use literaw_io::export::{Bits, ExportSettings, Format, SharpenAmount, SharpenFor};
use literaw_raw::{DecodeOptions, LibRawDecoder, RawDecoder};
use tauri::{AppHandle, Manager, Runtime};
use tokio_util::sync::CancellationToken;

use super::job::{DecodedExport, ExportImage, ExportRenderer, ExportRunner};
use super::pipeline::target_kind;
use crate::commands::batch::color_source;
use crate::commands::onboarding::settings_backend_to_api;
use crate::ipc::error::ErrorCode;
use crate::ipc::events::{DegradeReason, DevDegraded, emit_checked};
use crate::ipc::gpu::core_tier;
use crate::ipc::look;
use crate::ipc::retouch_faces::{
    ImageRetouchAnalysis, RetouchAnalysisStore, retouch_analysis_store,
};
use crate::ipc::version::SessionRegistry;
use crate::session::lens_db::LensDbHandle;
use crate::session::open::{auto_tca, cfa_of, lens_query, raw_error};
use crate::session::recover::export_with_recovery;
use crate::session::scene_masks::{SceneSegState, scene_digests};

/// Mounts [`ExportRunner`] with the real renderer. Needs the settings and the lens database.
pub fn mount_export<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    let sessions = app.clone();
    app.manage(ExportRunner::with_renderer(Arc::new(DevelopRenderer {
        lens_db: app.state::<LensDbHandle>().inner().clone(),
        settings: Arc::clone(app.state::<Arc<SettingsStore>>().inner()),
        lut_loader: look::render_loader(app),
        profile_loader: crate::profiles::store::render_loader(app),
        retouch_analysis: retouch_analysis_store(app),
        emit: Box::new(move |event| {
            if let Err(e) = emit_checked(&handle, &event) {
                tracing::warn!(error = %e, "export event not sent");
            }
        }),
        has_session: Box::new(move |image_id| {
            sessions
                .try_state::<SessionRegistry>()
                .is_some_and(|s| s.briefs().iter().any(|b| b.image_id == image_id))
        }),
        gpu: Mutex::default(),
        scene_masks: app
            .try_state::<Arc<SceneSegState>>()
            .map(|s| Arc::clone(&s)),
    })));
}

struct DevelopRenderer {
    lens_db: LensDbHandle,
    settings: Arc<SettingsStore>,
    lut_loader: Option<LutLoader>,
    profile_loader: ProfileLoader,
    retouch_analysis: RetouchAnalysisStore,
    emit: Box<dyn Fn(DevDegraded) + Send + Sync>,
    /// Whether an image is open: its preview then reports the degradations of its edits.
    has_session: Box<dyn Fn(&str) -> bool + Send + Sync>,
    /// Opened by the first export, with the `settings.gpu` it was opened for.
    gpu: Mutex<Option<(SelftestConfig, Arc<Gpu>)>>,
    scene_masks: Option<Arc<SceneSegState>>,
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    exporter: TileExporter,
    develop: OnceLock<Arc<Mutex<DevelopGpu>>>,
    warp: bool,
    tier: GpuTier,
}

impl Gpu {
    fn develop(&self) -> &Arc<Mutex<DevelopGpu>> {
        self.develop.get_or_init(|| {
            Arc::new(Mutex::new(DevelopGpu::new(
                self.device.clone(),
                self.queue.clone(),
            )))
        })
    }
}

/// The decoded RAW. Its pixels stay a mosaic until the render, because the next image is decoded
/// while this one renders.
struct Payload {
    source: DemosaicSource,
    color: Arc<ColorBaseSource>,
    profile: ResolvedProfile,
    cfa: CfaKind,
    map: GeomMap,
    ctx: RenderCtx,
    retouch_analysis: Option<ImageRetouchAnalysis>,
}

impl ExportRenderer for DevelopRenderer {
    fn decode(
        &self,
        image: &ExportImage,
        cancel: &CancellationToken,
    ) -> Result<DecodedExport, ErrorCode> {
        let params = image.params();
        let retouch_analysis = self.retouch_analysis.get(image.image_id());
        if let Some(path) = unsupported_edit(params, retouch_analysis.is_some()) {
            return Err(unsupported(image, path));
        }
        let profile = (self.profile_loader)(&params.profile.id).map_err(|err| {
            tracing::warn!(
                image = image.image_id(),
                profile = %params.profile.id,
                error = %err,
                "profile could not be resolved for export"
            );
            ErrorCode::InvalidArg
        })?;
        let path = image.path().ok_or(ErrorCode::NotFound)?;
        let options = DecodeOptions::default();
        let file = RawSource::open(path, &options.limits, cancel).map_err(|e| raw_error(e).code)?;
        let raw = LibRawDecoder
            .decode(&file, &options, cancel)
            .map_err(|e| raw_error(e).code)?;
        if raw.partial {
            tracing::warn!(
                image = image.image_id(),
                "RAW has data errors, the export may be incomplete"
            );
        }
        let color = Arc::new(color_source(&raw).map_err(|e| e.code)?);
        let (cfa, Some(kind)) = cfa_of(&raw.cfa) else {
            return Err(ErrorCode::DecodeUnsupportedCamera);
        };

        let size = (raw.width, raw.height);
        let shot = lens_query(raw.meta);
        let frame = SourceFrame {
            size,
            exif: raw.orientation,
            focal_35mm: shot.focal35_mm,
        };
        let source = DemosaicSource {
            mosaic: raw.mosaic,
            width: raw.width,
            height: raw.height,
            cfa,
            black_per_cfa: raw.color.black_per_cfa,
            white: raw.color.white,
            wb_ref: raw.color.wb_as_shot,
            partial: raw.partial,
        };
        let fast_hash = file.info().fast_hash.0.clone();
        // A seed that cannot be built fails the render right after; no correction until then.
        let lens = ImageLens::new(self.lens_db.get(), shot).resolve_with_auto_tca(
            &params.lens,
            size,
            || {
                auto_tca(&fast_hash, || {
                    build_from_mosaic(&source.raw_mosaic())
                        .map_or(TcaModel::Linear { k_r: 1.0, k_b: 1.0 }, |seed| {
                            estimate_tca_seed(&seed)
                        })
                })
            },
        );
        let map = GeomMap::of_image(&params.geometry, &frame, lens);
        Ok(DecodedExport {
            src_size: map.out_size,
            meta: SourceMeta {
                // shortcut: TIFF-based RAW only, CR3 and RAF export without EXIF; build the fields
                // from `ImageMeta` to cover them.
                exif: read_exif(file.as_bytes()).unwrap_or_default(),
                ..SourceMeta::default()
            },
            payload: Box::new(Payload {
                source,
                color,
                profile,
                cfa: kind,
                map,
                ctx: RenderCtx {
                    source_fast_hash: fast_hash,
                    decoder_version: LibRawDecoder.version(),
                    working_space: "rec2020_linear",
                    display_profile: None,
                    adapter: AdapterClass::Cpu,
                },
                retouch_analysis,
            }),
        })
    }

    #[allow(clippy::too_many_lines)] // one linear render: seed, executor, tiles
    fn render(
        &self,
        image: &ExportImage,
        decoded: DecodedExport,
        out_size: (u32, u32),
        settings: &ExportSettings,
        sink: &mut dyn RowSink,
        cancel: &CancellationToken,
    ) -> Result<(), ErrorCode> {
        let payload = decoded
            .payload
            .downcast::<Payload>()
            .map_err(|_| ErrorCode::Unknown)?;
        let Payload {
            source,
            color,
            profile,
            cfa,
            map,
            mut ctx,
            retouch_analysis,
        } = *payload;
        let params = image.params();
        if DevelopExecutor::ai_denoise_unavailable(params) && !(self.has_session)(image.image_id())
        {
            (self.emit)(DevDegraded {
                session_id: image.image_id().to_owned(),
                reason: DegradeReason::AiUnavailable,
                path: None,
            });
        }
        let vignette = VignetteParamsGpu::of_lens(map.lens.as_ref(), map.src_size);
        // Opposed highlight reconstruction needs a full N04 frame; prepare it once for the tiles.
        let source = Arc::new(source);
        let node = DemosaicNode::after_open(Arc::clone(&source)).with_vignette(vignette);
        let mut gpu = self.gpu(false)?;
        let l0_gpu = if gpu.warp {
            None
        } else {
            let develop = gpu.develop().lock().unwrap_or_else(PoisonError::into_inner);
            demosaic_l0_gpu(&node, params, Quality::Export, 0, cancel, &develop)
                .map_err(|e| exec_code(image, &e))?
        };
        let l0 = if let Some(l0) = l0_gpu {
            ctx.adapter = AdapterClass::Gpu;
            l0
        } else {
            demosaic_l0(&node, params, Quality::Export, 0, cancel)
                .map_err(|e| exec_code(image, &e))?
        };
        let active_color = color.with_profile(Some(&profile));
        let auto_wb = auto_wb(&ctx, &active_color, &vignette, &source, params)
            .map_err(|e| exec_code(image, &e))?;
        let config = DevelopConfig {
            color: SourceColor::Raw(color),
            long_edge_l0: l0.w.max(l0.h),
            noise_model: DevelopExecutor::needs_noise_model(params).then(|| {
                estimate_l0_noise(
                    demosaic_seed_key(&ctx, &node, params, Quality::Export, 0),
                    &l0,
                    source.wb_ref,
                )
            }),
            cfa: Some(cfa),
            lut_loader: self.lut_loader.clone(),
        };
        drop((node, source));
        // A tile is rendered once, so keeping its nodes would only cost RAM.
        let cache = MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 0,
        });
        let mut executor = DevelopExecutor::new(config, Arc::new(cache))
            // Keep the decoded profile stable across all tiles and export retries.
            .map(|exec| exec.with_profile_loader(Arc::new(move |_| Ok(profile.clone()))))
            .map_err(|e| exec_code(image, &e))?;
        executor.set_auto_wb(auto_wb);
        executor.set_max_delta_l(image.max_delta_l());
        if let Some(retouch) = retouch_analysis {
            executor.set_feature_analysis((*retouch.analysis).clone());
            executor.set_face_set(Arc::clone(&retouch.faces));
        }
        if DevelopExecutor::needs_ai_masks(params) {
            if let Some(service) = &self.scene_masks {
                executor.set_scene_masks(service.render_masks(&scene_digests(params)));
            }
            if executor.missing_ai_masks(params) {
                return Err(unsupported(image, "/masks"));
            }
        }
        let executor = Arc::new(executor);
        let mut source = executor
            .tile_source(
                ExportSource::Linear(Arc::new(l0)),
                params.clone(),
                ctx,
                image.image_id(),
                0,
                false,
                cancel.clone(),
            )
            .with_geometry(&map);
        if !gpu.warp {
            source.set_gpu(Some(Arc::clone(gpu.develop())));
        }
        let (map, _) = apply_export_resize(&map, out_size);
        let kind = target_kind(settings.color_space);
        let bits = bit_depth(&settings.format);
        let target = OutputTarget {
            kind,
            icc_hash: None,
            bits,
            dither: bits == BitDepth::U8,
        };
        let output = OutputTransform::new(target, None).map_err(|_| ErrorCode::Unknown)?;

        let attempt = |sink: &mut dyn RowSink, retry: bool| -> Result<ExportStats, PyrError> {
            if retry {
                gpu = self.gpu(true).map_err(|_| PyrError::DeviceLost)?;
                source.set_gpu((!gpu.warp).then(|| Arc::clone(gpu.develop())));
            }
            let post = OutputSharpenTilePost::new(
                &gpu.device,
                &gpu.queue,
                sharpen_config(settings),
                kind,
                [out_size.0, out_size.1],
                None,
            );
            let heal_ops = source.heal_regions(&map).map_err(|e| match e {
                ExecError::Cancelled => PyrError::Cancelled,
                e => PyrError::Render(e.to_string()),
            })?;
            let request = ExportRender {
                session: image.image_id(),
                map: &map,
                output: &output,
                lut: None,
                pre_n17_halo: source.pre_n17_halo(),
                heal_ops: &heal_ops,
                post: Some(&post),
                // Adapters of tier A and B have more than the 1 GiB the other rule asks for.
                tile: choose_tile_size(u64::MAX, gpu.tier, DegradeStep::None),
            };
            gpu.exporter
                .export(&request, &mut source, sink, cancel, &|_, _| {})
        };
        export_with_recovery(image.image_id(), cancel, sink, attempt, |e| (self.emit)(e))
            .map(drop)
            .map_err(|e| {
                if !matches!(e, PyrError::Cancelled) {
                    tracing::warn!(image = image.image_id(), error = %e, "image not exported");
                }
                match e {
                    PyrError::Cancelled => ErrorCode::Cancelled,
                    PyrError::OutOfMemory => ErrorCode::Oom,
                    PyrError::DeviceLost => ErrorCode::GpuDeviceLost,
                    PyrError::Sink(_) | PyrError::Render(_) => ErrorCode::Unknown,
                }
            })
    }
}

impl DevelopRenderer {
    /// The device of `settings.gpu`; a new one if the setting changed or the device was `lost`.
    fn gpu(&self, lost: bool) -> Result<Arc<Gpu>, ErrorCode> {
        let gpu = self.settings.get().gpu;
        let wanted = SelftestConfig {
            adapter: gpu.adapter,
            backend: settings_backend_to_api(gpu.backend),
            ..SelftestConfig::default()
        };
        let mut open = self.gpu.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((config, gpu)) = &*open
            && !lost
            && *config == wanted
        {
            return Ok(Arc::clone(gpu));
        }
        *open = None;
        let unavailable = |e: &dyn std::fmt::Display| {
            tracing::error!(error = %e, "no GPU device for the export");
            ErrorCode::GpuUnavailable
        };
        let (adapter, summary) = acquire_adapter(&wanted).map_err(|e| unavailable(&e))?;
        let limits = adapter.limits();
        let descriptor = wgpu::DeviceDescriptor {
            label: Some("export"),
            required_limits: limits,
            ..Default::default()
        };
        let (device, queue) = tauri::async_runtime::block_on(adapter.request_device(&descriptor))
            .map_err(|e| unavailable(&e))?;
        let gpu = Arc::new(Gpu {
            exporter: TileExporter::new(&device, &queue),
            develop: OnceLock::new(),
            warp: summary.warp,
            device,
            queue,
            tier: core_tier(summary.tier),
        });
        *open = Some((wanted, Arc::clone(&gpu)));
        Ok(gpu)
    }
}

/// Auto WB from the statistics of the preview seed, so both paths measure the same pixels.
fn auto_wb(
    ctx: &RenderCtx,
    color: &ColorBaseSource,
    vignette: &VignetteParamsGpu,
    source: &DemosaicSource,
    params: &DevelopParams,
) -> Result<Option<WbResolved>, ExecError> {
    if params.wb.mode != WbMode::Auto {
        return Ok(None);
    }
    let v = Some(vignette).filter(|v| v.enabled != 0 && v.v != 0.0);
    seed_auto_wb(ctx, color, v, || {
        build_from_mosaic_with_vignette(&source.raw_mosaic(), v)
    })
    .map(Some)
    .map_err(|e| ExecError::Other(e.to_string()))
}

fn exec_code(image: &ExportImage, e: &ExecError) -> ErrorCode {
    if !matches!(e, ExecError::Cancelled) {
        tracing::warn!(image = image.image_id(), error = %e, "image not exported");
    }
    match e {
        ExecError::Cancelled => ErrorCode::Cancelled,
        ExecError::Oom => ErrorCode::Oom,
        ExecError::DeviceLost => ErrorCode::GpuDeviceLost,
        ExecError::Other(_) => ErrorCode::Unknown,
    }
}

/// Logs which edit stops the export; `path` is a JSON Pointer into the params. The job summary
/// has room for the code only (`contracts/export_types.rs`).
fn unsupported(image: &ExportImage, path: &'static str) -> ErrorCode {
    tracing::warn!(
        image = image.image_id(),
        path,
        "this edit cannot be exported yet"
    );
    ErrorCode::InvalidArg
}

/// The first edit [`DevelopExecutor`] would skip or replace with only a warning. Keep in step with
/// SPEC-P11 `verification.md` §6.1.
fn unsupported_edit(p: &DevelopParams, has_retouch_analysis: bool) -> Option<&'static str> {
    let effects = &p.effects;
    [
        // Classic Remove stays locked by default (CHG-0076, `engine_unavailable`).
        ("/heal/ops", DevelopExecutor::heal_engine_unavailable(p)),
        (
            "/retouch",
            DevelopExecutor::has_unsupported_retouch(p, has_retouch_analysis),
        ),
        (
            "/effects",
            effects.grain.amount != 0
                || effects.vignette.amount != 0
                || effects.glow.amount != 0
                || effects.halation.amount != 0,
        ),
    ]
    .into_iter()
    .find_map(|(path, active)| active.then_some(path))
}

fn bit_depth(format: &Format) -> BitDepth {
    match format {
        Format::Tiff {
            bits: Bits::B16, ..
        }
        | Format::Png { bits: Bits::B16 } => BitDepth::U16,
        _ => BitDepth::U8,
    }
}

fn sharpen_config(settings: &ExportSettings) -> OutputSharpenConfig {
    let sharpen = &settings.sharpen;
    OutputSharpenConfig {
        for_: match sharpen.for_ {
            SharpenFor::None => OutputSharpenFor::None,
            SharpenFor::Screen => OutputSharpenFor::Screen,
            SharpenFor::Matte => OutputSharpenFor::Matte,
            SharpenFor::Glossy => OutputSharpenFor::Glossy,
        },
        amount: match sharpen.amount {
            SharpenAmount::Low => OutputSharpenAmount::Low,
            SharpenAmount::Standard => OutputSharpenAmount::Standard,
            SharpenAmount::High => OutputSharpenAmount::High,
        },
        skin_protect: sharpen.skin_protect,
        dpi: settings.resize.dpi,
    }
}

#[cfg(test)]
mod tests {
    use literaw_core::params::SourceKind;
    use serde_json::json;

    use super::*;

    // TC-INT-EXP-006: every edit the executor skips stops the export; the ones it runs do not.
    #[test]
    fn edits_the_executor_skips_are_refused() {
        let check = |patch: serde_json::Value| {
            let params = DevelopParams::from_sparse_json(&patch, SourceKind::Raw).expect("params");
            unsupported_edit(&params, false)
        };
        for (path, patch) in [
            ("/effects", json!({"effects": {"glow": {"amount": 10}}})),
            (
                "/retouch",
                json!({"retouch": {"layers": [{"id": "t1", "type": "liquify_face"}]}}),
            ),
        ] {
            assert_eq!(check(patch), Some(path));
        }
        for patch in [
            json!({}),
            json!({"wb": {"mode": "auto"}}),
            json!({"profile": {"id": "camera_matrix", "intensity": 50}}),
            json!({"profile": {"id": "dcp:0123456789abcdef", "intensity": 200}}),
            json!({"denoise": {"mode": "ai", "luma": 30}}),
            json!({"look": {"film_sim": "b_test_neg", "lut_id": "u_1"}}),
            json!({
                "denoise": {"luma": 30},
                "tone": {"shadows": 40},
                "presence": {"texture": 50, "clarity": 30, "dehaze": -25},
                "vibrance": 20
            }),
        ] {
            assert_eq!(check(patch), None);
        }

        let mut masked = DevelopParams::default();
        masked.masks.push(json!({}));
        // Refused by `render` when the plane is missing, no longer by path.
        assert!(DevelopExecutor::needs_ai_masks(&masked));

        let mut skin = DevelopParams::default();
        skin.retouch.layers.push(json!({
            "id": "r1",
            "type": "skin_smooth",
            "face_ref": {"faceId": "0000000000000001"},
            "ai": {"task": "face_parts", "classes": ["face_skin"]},
            "params": {"mode": "highpass", "amount": 50, "texture": 70}
        }));
        assert_eq!(unsupported_edit(&skin, false), Some("/retouch"));
        assert_eq!(unsupported_edit(&skin, true), None);

        let mut r02 = DevelopParams::default();
        r02.retouch.layers.push(json!({
            "id": "b1",
            "type": "blemish",
            "face_ref": {"faceId": "0000000000000001"},
            "params": {"amount": 100, "spots": []}
        }));
        r02.retouch.layers.push(json!({
            "id": "dc1",
            "type": "dark_circle",
            "face_ref": {"faceId": "0000000000000001"},
            "params": {"amount": 50}
        }));
        assert_eq!(unsupported_edit(&r02, false), Some("/retouch"));
        assert_eq!(unsupported_edit(&r02, true), None);

        for (kind, values) in [
            ("skin_redness", json!({"amount": 40})),
            ("skin_even", json!({"amount": 50})),
            ("skin_tone", json!({"preset": "cream", "amount": 40})),
        ] {
            let mut r03 = DevelopParams::default();
            r03.retouch.layers.push(json!({
                "id": "t1",
                "type": kind,
                "face_ref": {"faceId": "0000000000000001"},
                "ai": {"task": "face_parts", "classes": ["face_skin"]},
                "params": values
            }));
            assert_eq!(unsupported_edit(&r03, false), Some("/retouch"), "{kind}");
            assert_eq!(unsupported_edit(&r03, true), None, "{kind}");
            // A legacy layer without parameters is identity (REQ-R03-21).
            r03.retouch.layers[0]["params"] = json!(null);
            assert_eq!(unsupported_edit(&r03, false), None, "{kind}");
        }
    }
}
