//! T-P11-14 — preview and export recovery after an injected device loss.
#![allow(clippy::unwrap_used)]

use std::cell::Cell;
use std::path::Path;
use std::time::Instant;

use literaw_app::ipc::events::{DegradeReason, DevDegraded};
use literaw_app::session::edit_session::RenderOutcome;
use literaw_app::session::frames::FrameVariant;
use literaw_app::session::open::FrameJob;
use literaw_app::session::recover::{export_with_recovery, render_with_recovery};
use literaw_color::icc::TargetKind;
use literaw_core::compare::SourceFrame;
use literaw_core::export::{ExportRender, PyrError, RowInfo, RowSink, TileExporter, TileSource};
use literaw_core::geom::GeomMap;
use literaw_core::graph::{ExecError, Quality, RenderRequest, RequestKind, Roi};
use literaw_core::nodes::demosaic::{normalize::RawMosaic, pad::Cfa};
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::params::DevelopParams;
use literaw_core::pyramid::build::build_from_mosaic;
use literaw_core::tiles::ExportTile;
use literaw_gpu::nodes::demosaic::wgpu;
use literaw_io::export::encode::Encoder;
use literaw_io::export::encode::png::PngEncoder;
use literaw_io::export::metadata::EncodedMetadata;
use literaw_io::export::parse;
use serde_json::json;
use tokio_util::sync::CancellationToken;

fn assert_gpu_lost(events: &[DevDegraded]) {
    assert_eq!(
        events,
        &[DevDegraded {
            session_id: "s1".into(),
            reason: DegradeReason::GpuLost,
            path: None,
        }]
    );
}

fn png_sink(dir: &Path, name: &str) -> PngEncoder {
    let settings = parse(
        &json!({
            "format": { "kind": "png", "bits": "8" },
            "colorSpace": "srgb",
            "destination": { "kind": "sameAsSource" }
        }),
        false,
    )
    .unwrap();
    PngEncoder::new_temp(dir, name, &settings, &[], &EncodedMetadata::default()).unwrap()
}

fn image_map(params: &DevelopParams, size: (u32, u32)) -> GeomMap {
    let source = SourceFrame {
        size,
        exif: 1,
        focal_35mm: None,
    };
    GeomMap::of_image(&params.geometry, &source, None)
}

// TC-INT-PIPE-014
#[test]
fn preview_rebuilds_l2_and_retries_the_same_generation() {
    let raw = RawMosaic {
        mosaic: &[8192; 32 * 24],
        width: 32,
        height: 24,
        cfa: &Cfa::Bayer([[0, 1], [1, 2]]),
        black_per_cfa: &[0.0; 4],
        white: 16384.0,
        wb_ref: [1.0; 3],
    };
    let mut pyramid = build_from_mosaic(&raw).unwrap();
    let expected = pyramid.level(2).unwrap().data.clone();
    pyramid.trim(3);
    let mut params = DevelopParams::default();
    params.tone.shadows = 15;
    let map = image_map(&params, (8, 6));
    let req = RenderRequest {
        kind: RequestKind::Render,
        session_id: "s1".into(),
        rev: 7,
        roi: Roi {
            x: 0,
            y: 0,
            w: 8,
            h: 6,
        },
        level: 2,
        quality: Quality::Settled,
        first_dirty: None,
    };
    let frame = FrameJob {
        generation: 42,
        variant: FrameVariant::After,
        params: &params,
        map: &map,
        req: &req,
        cancel: &CancellationToken::new(),
    };
    let mut device = 0;
    let mut events = Vec::new();
    let mut attempts = 0;
    let start = Instant::now();
    render_with_recovery(
        &pyramid,
        &frame,
        &raw,
        &mut device,
        || Ok(1),
        |device, pyramid, job| {
            attempts += 1;
            assert_eq!(
                (job.generation, job.req.rev, job.params.tone.shadows),
                (42, 7, 15)
            );
            if *device == 0 {
                assert!(!pyramid.has_level(2));
                return Err(ExecError::DeviceLost);
            }
            assert_eq!(pyramid.level(2).unwrap().data, expected);
            Ok(RenderOutcome::default())
        },
        |event| events.push(event),
    )
    .unwrap();
    assert_eq!(attempts, 2);
    assert_gpu_lost(&events);
    eprintln!("Preview simulated device loss: {:.2?}", start.elapsed());
}

struct Source {
    lose_at: Option<u32>,
    tiles: u32,
}

impl TileSource for Source {
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _: &mut wgpu::CommandEncoder,
        tile: &ExportTile,
    ) -> Result<wgpu::Texture, PyrError> {
        self.tiles += 1;
        if Some(self.tiles) == self.lose_at {
            return Err(PyrError::DeviceLost);
        }
        let roi = tile.source_roi;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: roi.w,
                height: roi.h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        // Vary the f16 mantissa by absolute row so a repeated band changes the file.
        let pixels: Vec<_> = (roi.y..roi.y + roi.h)
            .flat_map(|y| {
                let sample = 0x3000 + u16::try_from(y % 1024).unwrap();
                (0..roi.w).flat_map(move |_| [sample; 4].into_iter().flat_map(u16::to_le_bytes))
            })
            .collect();
        queue.write_texture(
            texture.as_image_copy(),
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8 * roi.w),
                rows_per_image: None,
            },
            texture.size(),
        );
        Ok(texture)
    }
}

// TC-INT-PYR-009
#[test]
fn export_restarts_after_a_band_and_matches_uninterrupted_png() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let request_adapter =
        || rt.block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()));
    let Ok(adapter) = request_adapter() else {
        eprintln!("Skipping tile export on a host without a GPU adapter");
        return;
    };
    eprintln!("Adapter: {:?}", adapter.get_info());
    let request_device = |adapter: &wgpu::Adapter| {
        rt.block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .unwrap()
    };
    let (device, queue) = request_device(&adapter);
    let map = image_map(&DevelopParams::default(), (80, 384));
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U8,
            dither: true,
        },
        None,
    )
    .unwrap();
    let req = ExportRender {
        session: "s1",
        map: &map,
        output: &output,
        lut: None,
        pre_n17_halo: 0,
        heal_ops: &[],
        post: None,
        tile: 128,
    };
    let dir = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let completed = Cell::new(0);
    let run = |exporter: &TileExporter, sink: &mut dyn RowSink, lose_at| {
        let mut source = Source { lose_at, tiles: 0 };
        exporter.export(&req, &mut source, sink, &cancel, &|done, _| {
            completed.set(done);
        })
    };
    let exporter = TileExporter::new(&device, &queue);
    let mut partial = png_sink(dir.path(), "partial.png");
    assert!(matches!(
        run(&exporter, &mut partial, Some(3)),
        Err(PyrError::DeviceLost)
    ));
    assert_eq!(completed.get(), 1);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);

    let mut reference = png_sink(dir.path(), "reference.png");
    run(&exporter, &mut reference, None).unwrap();
    let reference = reference.commit(false).unwrap();

    let mut sink = png_sink(dir.path(), "recovered.png");
    let dest = dir.path().join("recovered.png");
    let mut events = Vec::new();
    let stats = export_with_recovery(
        req.session,
        &cancel,
        &mut sink,
        |sink, retry| {
            assert!(!dest.exists());
            if retry {
                assert_eq!(completed.get(), 1);
                let (replacement, replacement_queue) = request_device(&request_adapter().unwrap());
                run(
                    &TileExporter::new(&replacement, &replacement_queue),
                    sink,
                    None,
                )
            } else {
                run(&exporter, sink, Some(3))
            }
        },
        |event| events.push(event),
    )
    .unwrap();
    assert_eq!(stats.tiles, 3);
    assert_gpu_lost(&events);
    assert!(!dest.exists());
    let recovered = sink.commit(false).unwrap();
    assert_eq!(
        std::fs::read(reference).unwrap(),
        std::fs::read(recovered).unwrap()
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

// TC-INT-PYR-009
#[test]
fn repeated_loss_or_cancel_aborts_the_partial_png() {
    for cancel_on_loss in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut sink = png_sink(dir.path(), "out.png");
        let cancel = CancellationToken::new();
        let mut attempts = 0;
        let err = export_with_recovery(
            "s1",
            &cancel,
            &mut sink,
            |sink, retry| {
                attempts += 1;
                sink.begin(RowInfo {
                    width: 1,
                    height: 2,
                    channels: 3,
                    bits: 8,
                })?;
                sink.push_band(0, 1, &[1, 2, 3])?;
                if cancel_on_loss && !retry {
                    cancel.cancel();
                }
                Err(PyrError::DeviceLost)
            },
            |_| {},
        )
        .unwrap_err();
        if cancel_on_loss {
            assert!(matches!(err, PyrError::Cancelled));
            assert_eq!(attempts, 1);
        } else {
            assert!(matches!(err, PyrError::DeviceLost));
            assert_eq!(attempts, 2);
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
