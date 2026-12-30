//! SPEC-P12 T-P12-15 — deterministic export files using the Develop executor and real encoders.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use literaw_color::icc::{TargetKind, icc_bytes_for};
use literaw_core::compare::SourceFrame;
use literaw_core::export::{ExportRender, ExportSource, TileExporter};
use literaw_core::geom::GeomMap;
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, MemoryNodeCache, RenderCtx,
    SourceColor,
};
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_core::pyramid::LinearImage;
use literaw_io::export::encode::Encoder;
use literaw_io::export::encode::jpeg::JpegEncoder;
use literaw_io::export::encode::png::PngEncoder;
use literaw_io::export::encode::tiff::TiffEncoder;
use literaw_io::export::metadata::{MetadataWriter, SourceMeta};
use literaw_io::export::{Bits, ColorSpace, ExportSettings, Format, parse};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

// TC-GOLD-EXP-004 — same-adapter case, complete files including ICC and metadata.
#[test]
fn exports_are_byte_identical_across_fresh_renders_on_one_adapter() {
    let manifest: Value = serde_json::from_str(include_str!("../manifests/g-exp.json")).unwrap();
    let seeds: Vec<u32> = serde_json::from_value(manifest["seeds"].clone()).unwrap();
    let settings: Vec<_> = manifest["settings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| parse(value, false).unwrap())
        .collect();
    assert_eq!((seeds.len(), settings.len()), (10, 5));

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
    else {
        eprintln!("SKIP TC-GOLD-EXP-004: no wgpu adapter");
        return;
    };
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .unwrap();
    let gpu = TileExporter::new(&device, &queue);

    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let reference = export_matrix(&gpu, first.path(), &seeds, &settings);
    // Cross a clock-second boundary so timestamped ICC or EXIF bytes can be detected.
    std::thread::sleep(Duration::from_secs(1));
    let repeated = export_matrix(&gpu, second.path(), &seeds, &settings);
    assert_eq!(reference.len(), repeated.len());
    for (a, b) in reference.iter().zip(repeated) {
        let bytes = fs::read(a).unwrap();
        assert!(!bytes.is_empty(), "empty export: {:?}", a.file_name());
        assert!(
            bytes == fs::read(b).unwrap(),
            "export files differ: {:?}",
            a.file_name()
        );
    }
    eprintln!(
        "TC-GOLD-EXP-004: {} byte-identical pairs on {}",
        reference.len(),
        adapter.get_info().name
    );
}

fn export_matrix(
    gpu: &TileExporter,
    dir: &Path,
    seeds: &[u32],
    settings: &[ExportSettings],
) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for &seed in seeds {
        let image = scene(seed);
        for (index, settings) in settings.iter().enumerate() {
            let kind = match settings.color_space {
                ColorSpace::Srgb => TargetKind::Srgb,
                ColorSpace::DisplayP3 => TargetKind::DisplayP3,
                ColorSpace::AdobeRgb => TargetKind::AdobeRgbCompatible,
                ColorSpace::Rec2020 => TargetKind::Rec2020,
            };
            let file = match settings.format {
                Format::Jpeg { .. } => export::<JpegEncoder>(
                    gpu,
                    dir,
                    &image,
                    settings,
                    BitDepth::U8,
                    kind,
                    &format!("{seed}-{index}.jpg"),
                ),
                Format::Tiff {
                    bits: Bits::B16, ..
                } => export::<TiffEncoder>(
                    gpu,
                    dir,
                    &image,
                    settings,
                    BitDepth::U16,
                    kind,
                    &format!("{seed}-{index}.tif"),
                ),
                Format::Png { bits: Bits::B16 } => export::<PngEncoder>(
                    gpu,
                    dir,
                    &image,
                    settings,
                    BitDepth::U16,
                    kind,
                    &format!("{seed}-{index}.png"),
                ),
                ref unsupported => panic!("unexpected G-EXP format {unsupported:?}"),
            };
            files.push(file);
        }
    }
    files
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(result) = future.as_mut().poll(&mut context) {
            return result;
        }
        std::thread::yield_now();
    }
}

fn scene(seed: u32) -> Arc<LinearImage> {
    let (w, h) = (160, 112);
    let mut data = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let hash = (seed + x + y * w).wrapping_mul(0x9E37_79B1) >> 16;
            let texture = 0.9 + 0.2 * f32::from(u16::try_from(hash).unwrap()) / 65535.0;
            let horizontal = f32::from(u16::try_from(x).unwrap()) / 160.0;
            let vertical = f32::from(u16::try_from(y).unwrap()) / 112.0;
            data.push([
                (0.04 + 0.75 * horizontal) * texture,
                (0.04 + 0.70 * vertical) * texture,
                (0.04 + 0.65 * (1.0 - horizontal * vertical)) * texture,
                0.0,
            ]);
        }
    }
    Arc::new(LinearImage { w, h, data })
}

fn export<E: Encoder>(
    gpu: &TileExporter,
    dir: &Path,
    image: &Arc<LinearImage>,
    settings: &ExportSettings,
    bits: BitDepth,
    kind: TargetKind,
    name: &str,
) -> PathBuf {
    let mut params = DevelopParams::defaults_for(SourceKind::Rgb);
    params.exposure.ev = 0.35;
    let size = (image.w, image.h);
    let map = GeomMap::of_image(
        &params.geometry,
        &SourceFrame {
            size,
            exif: 1,
            focal_35mm: None,
        },
        None,
    );
    let executor = Arc::new(
        DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::WorkingRgb,
                long_edge_l0: image.w,
                noise_model: None,
                cfa: None,
                lut_loader: None,
            },
            Arc::new(MemoryNodeCache::new(CacheBudget {
                gpu_bytes: 0,
                cpu_bytes: 32 << 20,
            })),
        )
        .unwrap(),
    );
    let cancel = CancellationToken::new();
    let mut tiles = executor.tile_source(
        ExportSource::Linear(Arc::clone(image)),
        params,
        RenderCtx {
            source_fast_hash: "g-exp".into(),
            decoder_version: "synthetic".into(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter: AdapterClass::Cpu,
        },
        "g-exp",
        0,
        false,
        cancel.clone(),
    );
    let output = OutputTransform::new(
        OutputTarget {
            kind,
            icc_hash: None,
            bits,
            dither: true,
        },
        None,
    )
    .unwrap();
    let request = ExportRender {
        session: "g-exp",
        map: &map,
        output: &output,
        lut: None,
        pre_n17_halo: tiles.pre_n17_halo(),
        heal_ops: &[],
        post: None,
        tile: 128,
    };
    let icc = icc_bytes_for(kind).unwrap();
    let mut source = SourceMeta::default();
    source.xmp.rating = Some(3);
    let metadata = MetadataWriter::build(
        &source,
        map.out_size.0,
        map.out_size.1,
        settings.resize.dpi,
        settings.color_space,
        settings.metadata.policy,
        env!("CARGO_PKG_VERSION"),
    );
    let mut encoder = E::new_temp(dir, name, settings, &icc, &metadata).unwrap();
    gpu.export(&request, &mut tiles, &mut encoder, &cancel, &|_, _| {})
        .unwrap();
    encoder.commit(false).unwrap()
}
