//! The production [`ExportRenderer`] (SPEC-P12 T-P12-11): LibRaw decode, full-size N04, then the
//! Develop executor of the preview behind [`TileExporter`] (CHG-0085).

use std::sync::{Arc, Mutex, PoisonError};

use literaw_core::compare::SourceFrame;
use literaw_core::export::{
    ExportRender, ExportSource, ExportStats, PyrError, RowSink, TileExporter,
};
use literaw_core::geom::GeomMap;
use literaw_core::graph::{
    AdapterClass, CacheBudget, CachePayload, DevelopConfig, DevelopExecutor, ExecError,
    MemoryNodeCache, NodeExec, NodeInput, Quality, RenderCtx, Roi, SourceColor,
};
use literaw_core::memory::DegradeStep;
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::demosaic::{CfaKind, DemosaicNode, DemosaicSource};
use literaw_core::nodes::denoise::NoiseModel;
use literaw_core::nodes::denoise::noise_model::estimate_noise;
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::nodes::output_sharpen::{
    OutputSharpenAmount, OutputSharpenConfig, OutputSharpenFor, OutputSharpenTilePost,
    apply_export_resize,
};
use literaw_core::optics::resolve::ImageLens;
use literaw_core::params::{DenoiseMode, DevelopParams, WbMode};
use literaw_core::pyramid::LinearImage;
use literaw_core::pyramid::level::GpuTier;
use literaw_core::raw::RawSource;
use literaw_core::settings::SettingsStore;
use literaw_core::tiles::choose_tile_size;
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
use crate::ipc::events::{DevDegraded, emit_checked};
use crate::ipc::gpu::core_tier;
use crate::session::lens_db::LensDbHandle;
use crate::session::open::{cfa_of, lens_query, raw_error};
use crate::session::recover::export_with_recovery;

/// Mounts [`ExportRunner`] with the real renderer. Needs the settings and the lens database.
pub fn mount_export<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    app.manage(ExportRunner::with_renderer(Arc::new(DevelopRenderer {
        lens_db: app.state::<LensDbHandle>().inner().clone(),
        settings: Arc::clone(app.state::<Arc<SettingsStore>>().inner()),
        emit: Box::new(move |event| {
            if let Err(e) = emit_checked(&handle, &event) {
                tracing::warn!(error = %e, "export event not sent");
            }
        }),
        gpu: Mutex::default(),
    })));
}

struct DevelopRenderer {
    lens_db: LensDbHandle,
    settings: Arc<SettingsStore>,
    emit: Box<dyn Fn(DevDegraded) + Send + Sync>,
    /// Opened by the first export, with the `settings.gpu` it was opened for.
    gpu: Mutex<Option<(SelftestConfig, Arc<Gpu>)>>,
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    exporter: TileExporter,
    tier: GpuTier,
}

/// The decoded RAW. Its pixels stay a mosaic until the render, because the next image is decoded
/// while this one renders.
struct Payload {
    source: DemosaicSource,
    color: Arc<ColorBaseSource>,
    cfa: CfaKind,
    map: GeomMap,
    ctx: RenderCtx,
}

impl ExportRenderer for DevelopRenderer {
    fn decode(
        &self,
        image: &ExportImage,
        cancel: &CancellationToken,
    ) -> Result<DecodedExport, ErrorCode> {
        let params = image.params();
        if let Some(path) = unsupported_edit(params) {
            return Err(unsupported(image, path));
        }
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
        let lens = ImageLens::new(self.lens_db.get(), shot).resolve(&params.lens, size);
        if lens
            .as_ref()
            .is_some_and(|l| l.vignette.is_some() && l.v_vig != 0.0)
        {
            return Err(unsupported(image, "/lens/vignette"));
        }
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
                source: DemosaicSource {
                    mosaic: raw.mosaic,
                    width: raw.width,
                    height: raw.height,
                    cfa,
                    black_per_cfa: raw.color.black_per_cfa,
                    white: raw.color.white,
                    wb_ref: raw.color.wb_as_shot,
                    partial: raw.partial,
                },
                color,
                cfa: kind,
                map,
                ctx: RenderCtx {
                    source_fast_hash: file.info().fast_hash.0.clone(),
                    decoder_version: LibRawDecoder.version(),
                    working_space: "rec2020_linear",
                    display_profile: None,
                    adapter: AdapterClass::Cpu,
                },
            }),
        })
    }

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
            cfa,
            map,
            ctx,
        } = *payload;
        let params = image.params();
        let wb = source.wb_ref;
        let l0 = demosaic(source, params, cancel).map_err(|e| exec_code(image, &e))?;
        let denoise = params.denoise.luma > 0 || params.denoise.chroma > 0;
        let config = DevelopConfig {
            color: SourceColor::Raw(color),
            long_edge_l0: l0.w.max(l0.h),
            noise_model: denoise.then(|| noise_model(&l0, wb)),
            cfa: Some(cfa),
            lut_loader: None,
        };
        // A tile is rendered once, so keeping its nodes would only cost RAM.
        let cache = MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 0,
        });
        let executor = DevelopExecutor::new(config, Arc::new(cache))
            .map(Arc::new)
            .map_err(|e| exec_code(image, &e))?;
        let l0 = Arc::new(l0);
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

        let mut gpu = self.gpu(false)?;
        let attempt = |sink: &mut dyn RowSink, retry: bool| -> Result<ExportStats, PyrError> {
            if retry {
                gpu = self.gpu(true).map_err(|_| PyrError::DeviceLost)?;
            }
            let post = OutputSharpenTilePost::new(
                &gpu.device,
                &gpu.queue,
                sharpen_config(settings),
                kind,
                [out_size.0, out_size.1],
                None,
            );
            let mut source = executor.tile_source(
                ExportSource::Linear(Arc::clone(&l0)),
                params.clone(),
                ctx.clone(),
                image.image_id(),
                0,
                false, // `decode` refuses an active vignette
                cancel.clone(),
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
            device,
            queue,
            tier: core_tier(summary.tier),
        });
        *open = Some((wanted, Arc::clone(&gpu)));
        Ok(gpu)
    }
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
/// SPEC-P11 `verification.md` §6.1; the lens vignette is checked once the lens is known.
fn unsupported_edit(p: &DevelopParams) -> Option<&'static str> {
    let (denoise, presence, look, effects) = (&p.denoise, &p.presence, &p.look, &p.effects);
    [
        // Classic Remove stays locked by default (CHG-0076, `engine_unavailable`).
        ("/heal/ops", DevelopExecutor::heal_engine_unavailable(p)),
        ("/masks", !p.masks.is_empty()),
        ("/retouch", !p.retouch.layers.is_empty()),
        ("/wb/mode", p.wb.mode == WbMode::Auto),
        (
            "/profile",
            !matches!(p.profile.id.as_str(), "vn_neutral" | "camera_matrix")
                || p.profile.intensity != 100,
        ),
        (
            "/denoise/mode",
            denoise.mode == DenoiseMode::Ai && (denoise.luma > 0 || denoise.chroma > 0),
        ),
        // N10 needs the whole frame, an export runs in tiles.
        (
            "/presence",
            presence.texture != 0 || presence.clarity != 0 || presence.dehaze != 0,
        ),
        (
            "/look",
            (look.film_sim.is_some() || look.lut_id.is_some()) && look.amount != 0,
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

/// N04 of the whole image. Done once here because the default highlight reconstruction needs the
/// whole frame: [`ExportSource::Raw`] would repeat it for every tile.
fn demosaic(
    source: DemosaicSource,
    params: &DevelopParams,
    cancel: &CancellationToken,
) -> Result<LinearImage, ExecError> {
    let (w, h) = (source.width, source.height);
    let node = DemosaicNode::new(Arc::new(source));
    let run = |w, h| {
        node.run_cpu(
            params,
            NodeInput {
                inputs: &[],
                roi: Roi { x: 0, y: 0, w, h },
                level: 0,
                quality: Quality::Export,
                cancel,
            },
        )
    };
    // The first run of the node is always half-size.
    run(w.min(6), h.min(6))?;
    let CachePayload::Cpu(rgba) = run(w, h)?.payload else {
        return Err(ExecError::Other("N04 did not return f32 RGBA".into()));
    };
    let data = rgba.as_chunks::<4>().0.to_vec();
    if data.len() != w as usize * h as usize {
        return Err(ExecError::Other("N04 is not full size".into()));
    }
    Ok(LinearImage { w, h, data })
}

/// Noise of the central 50 % × 50 % (SPEC-P09 plan §2.4).
fn noise_model(l0: &LinearImage, wb: [f32; 3]) -> NoiseModel {
    let (w, h) = (l0.w / 2, l0.h / 2);
    let (left, top) = ((l0.w - w) / 2, (l0.h - h) / 2);
    let mut crop = Vec::with_capacity(w as usize * h as usize);
    for y in top..top + h {
        let from = y as usize * l0.w as usize + left as usize;
        let row = &l0.data[from..from + w as usize];
        crop.extend(row.iter().map(|&[r, g, b, _]| [r, g, b]));
    }
    estimate_noise(&crop, w, h, 1.0, wb)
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
            unsupported_edit(&params)
        };
        for (path, patch) in [
            ("/wb/mode", json!({"wb": {"mode": "auto"}})),
            ("/profile", json!({"profile": {"id": "other"}})),
            ("/profile", json!({"profile": {"intensity": 50}})),
            ("/denoise/mode", json!({"denoise": {"mode": "ai"}})),
            ("/presence", json!({"presence": {"clarity": 10}})),
            ("/look", json!({"look": {"film_sim": "film"}})),
            ("/look", json!({"look": {"lut_id": "u_1"}})),
            ("/effects", json!({"effects": {"glow": {"amount": 10}}})),
        ] {
            assert_eq!(check(patch), Some(path));
        }
        for patch in [
            json!({}),
            json!({"look": {"lut_id": "u_1", "amount": 0}}),
            json!({"denoise": {"luma": 30}, "tone": {"shadows": 40}, "vibrance": 20}),
        ] {
            assert_eq!(check(patch), None);
        }

        let mut masked = DevelopParams::default();
        masked.masks.push(json!({}));
        assert_eq!(unsupported_edit(&masked), Some("/masks"));
    }
}
