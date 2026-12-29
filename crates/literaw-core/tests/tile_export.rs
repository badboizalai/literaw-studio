//! SPEC-P11 T-P11-13 — tile export: order, memory, cancel, seams and determinism.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::unwrap_used
)]

mod export_util;

use std::cell::Cell;
use std::time::{Duration, Instant};

use export_util::{MosaicSource, gpu, identity};
use literaw_color::cat::bradford_xy;
use literaw_color::icc::TargetKind;
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D50_XY, D65_XY, SRGB, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::export::{
    ExportRender, ExportStats, PyrError, RowInfo, RowSink, SinkErr, TileExporter, TilePost,
    TileSource,
};
use literaw_core::geom::frames::{Homography, perspective_homography};
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::nodes::geometry::{WarpFilter, warp_cpu};
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::Perspective;
use literaw_core::pyramid::LinearImage;
use literaw_core::tiles::ExportTile;
use literaw_gpu::nodes::demosaic::wgpu::{self, util::DeviceExt};
use tokio_util::sync::CancellationToken;

/// Checks the row contract and, when `keep`, stores the image.
#[derive(Default)]
struct Recorder {
    keep: bool,
    info: Option<RowInfo>,
    next: u32,
    heights: Vec<u32>,
    pixels: Vec<u8>,
    finished: u32,
    aborted: u32,
    fail_at: Option<u32>,
    delay: Duration,
}

impl RowSink for Recorder {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        self.info = Some(info);
        Ok(())
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        let info = self.info.unwrap();
        assert_eq!(y0, self.next, "band out of order");
        assert_eq!(
            rows.len(),
            info.width as usize * height as usize * 3 * usize::from(info.bits / 8)
        );
        std::thread::sleep(self.delay);
        if self.fail_at.is_some_and(|y| y0 >= y) {
            return Err(SinkErr::Disk);
        }
        self.next += height;
        self.heights.push(height);
        if self.keep {
            self.pixels.extend_from_slice(rows);
        }
        Ok(())
    }

    fn restart(&mut self) -> Result<(), SinkErr> {
        panic!("the exporter never restarts a sink by itself");
    }

    fn finish(&mut self) -> Result<(), SinkErr> {
        assert_eq!(self.next, self.info.unwrap().height, "rows are missing");
        self.finished += 1;
        Ok(())
    }

    fn abort(&mut self) {
        self.aborted += 1;
    }
}

fn transform(bits: BitDepth) -> OutputTransform {
    let target = OutputTarget {
        kind: TargetKind::Srgb,
        icc_hash: None,
        bits,
        dither: true,
    };
    OutputTransform::new(target, None).unwrap()
}

fn request<'a>(map: &'a GeomMap, output: &'a OutputTransform, tile: u32) -> ExportRender<'a> {
    ExportRender {
        session: "test",
        map,
        output,
        lut: None,
        pre_n17_halo: 0,
        heal_ops: &[],
        post: None,
        tile,
    }
}

fn export(
    exporter: &TileExporter,
    source: &mut dyn TileSource,
    req: &ExportRender<'_>,
) -> (Vec<u8>, ExportStats) {
    let mut sink = Recorder {
        keep: true,
        ..Recorder::default()
    };
    let never = CancellationToken::new();
    let stats = exporter
        .export(req, source, &mut sink, &never, &|_, _| {})
        .unwrap();
    assert_eq!((sink.finished, sink.aborted), (1, 0));
    (sink.pixels, stats)
}

/// Rotation, crop and downscale to 70 %.
fn edited(size: (u32, u32)) -> GeomMap {
    let mut map = identity(size);
    map.crop = CropRect {
        x: 0.06,
        y: 0.06,
        w: 0.88,
        h: 0.88,
        angle_deg: 2.0,
    };
    map.out_scale = 0.7;
    let px = |n: u32| (f64::from(n) * 0.88 * 0.7) as u32;
    map.out_size = (px(size.0), px(size.1));
    map
}

fn allocated(device: &wgpu::Device) -> Option<u64> {
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    device
        .generate_allocator_report()
        .map(|r| r.total_allocated_bytes)
}

fn codes16(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect()
}

/// Checks, at each upload, how far the readback is behind.
struct Staged<'a> {
    inner: MosaicSource,
    started: u32,
    done: &'a Cell<u32>,
}

impl TileSource for Staged<'_> {
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        tile: &ExportTile,
    ) -> Result<wgpu::Texture, PyrError> {
        // Tile n+1 is uploaded while n is on the GPU and n−1 has been read back.
        assert_eq!(self.done.get(), self.started.saturating_sub(1));
        self.started += 1;
        self.inner.encode(device, queue, enc, tile)
    }
}

// TC-INT-PYR-007 (AC-P11-14): synthetic 102 MP, 16-bit.
#[test]
fn bands_arrive_in_order_within_the_memory_budget_at_102mp() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-PYR-007: no adapter");
        return;
    };
    let size = (11648, 8736);
    let map = identity(size);
    let output = transform(BitDepth::U16);
    let done = Cell::new(0);
    let mut source = Staged {
        inner: MosaicSource::new(&device, size),
        started: 0,
        done: &done,
    };
    let mut req = request(&map, &output, 1024);
    req.pre_n17_halo = 126; // N04N, the largest declared halo
    let mut sink = Recorder::default();
    let never = CancellationToken::new();
    let start = Instant::now();
    let stats = TileExporter::new(&device, &queue)
        .export(&req, &mut source, &mut sink, &never, &|n, total| {
            assert_eq!((n, total), (done.get() + 1, 12 * 9));
            done.set(n);
        })
        .unwrap();
    eprintln!("TC-INT-PYR-007: {stats:?} in {:?}", start.elapsed());
    assert_eq!((sink.finished, sink.aborted), (1, 0));
    assert_eq!(sink.heights[..8], [1024; 8]);
    assert_eq!(sink.heights[8..], [544]);
    assert_eq!((stats.tiles, stats.tile_size, done.get()), (108, 1024, 108));
    assert!(stats.ram_peak_extra <= 400_000_000);
    // `None` only for a backend without an allocator report.
    if let Some(vram) = stats.vram_peak {
        assert!(vram > 0 && vram <= 450_000_000, "{vram}");
    }
}

// TC-INT-PYR-007 (REQ-P11-16): a strong downscale enlarges the source region of each tile; the
// exporter then uses smaller tiles instead of more VRAM.
#[test]
fn strong_downscale_shrinks_tiles_to_keep_vram_bounded() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-PYR-007 downscale: no adapter");
        return;
    };
    let size = (6000, 4000);
    let mut map = identity(size);
    (map.out_size, map.out_scale) = ((1500, 1000), 0.25);
    let output = transform(BitDepth::U8);
    let mut source = MosaicSource::new(&device, size);
    let (pixels, stats) = export(
        &TileExporter::new(&device, &queue),
        &mut source,
        &request(&map, &output, 1024),
    );
    assert_eq!(pixels.len(), 1500 * 1000 * 3);
    assert_eq!(stats.tile_size, 256);
    if let Some(vram) = stats.vram_peak {
        assert!(vram <= 450_000_000, "{vram}");
    }
}

// TC-INT-PYR-008 (AC-P11-17): cancel at tile 20 of a 61 MP export.
#[test]
fn cancel_stops_within_200ms_aborts_once_and_frees_vram() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-PYR-008: no adapter");
        return;
    };
    let size = (9504, 6336);
    let map = identity(size);
    let output = transform(BitDepth::U16);
    let mut source = MosaicSource::new(&device, size);
    let exporter = TileExporter::new(&device, &queue);
    let mut sink = Recorder::default();
    let cancel = CancellationToken::new();
    let cancelled_at = Cell::new(None);
    let req = request(&map, &output, 1024);
    let before = allocated(&device);
    let result = exporter.export(&req, &mut source, &mut sink, &cancel, &|n, _| {
        assert!(n <= 20, "a tile was finished after the cancel");
        if n == 20 {
            cancelled_at.set(Some(Instant::now()));
            cancel.cancel();
        }
    });
    let latency = cancelled_at.get().unwrap().elapsed();
    let after = allocated(&device);
    eprintln!("TC-INT-PYR-008: stopped after {latency:?}, VRAM {before:?} -> {after:?}");
    assert!(matches!(result, Err(PyrError::Cancelled)));
    assert!(latency <= Duration::from_millis(200), "{latency:?}");
    assert_eq!((sink.finished, sink.aborted), (0, 1));
    if let (Some(before), Some(after)) = (before, after) {
        assert!(before.abs_diff(after) <= 16 << 20);
    }

    // Already cancelled: nothing is rendered, the temp file still goes away.
    let mut sink = Recorder::default();
    let result = exporter.export(&req, &mut source, &mut sink, &cancel, &|_, _| {
        panic!("rendered")
    });
    assert!(matches!(result, Err(PyrError::Cancelled)));
    assert!(sink.info.is_none());
    assert_eq!((sink.finished, sink.aborted), (0, 1));
}

// TC-INT-PYR-008: a cancel while the sink is the bottleneck, then a failing sink.
#[test]
fn slow_or_failing_sink_aborts_once() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-PYR-008 sink: no adapter");
        return;
    };
    let size = (1024, 2048);
    let map = identity(size);
    let output = transform(BitDepth::U8);
    let mut source = MosaicSource::new(&device, size);
    let exporter = TileExporter::new(&device, &queue);
    let req = request(&map, &output, 128);

    let cancel = CancellationToken::new();
    let mut sink = Recorder {
        delay: Duration::from_millis(50),
        ..Recorder::default()
    };
    let result = exporter.export(&req, &mut source, &mut sink, &cancel, &|n, total| {
        if n == total {
            cancel.cancel(); // every tile is done, bands are still queued
        }
    });
    assert!(matches!(result, Err(PyrError::Cancelled)));
    assert_eq!((sink.finished, sink.aborted), (0, 1));

    let mut sink = Recorder {
        fail_at: Some(256),
        ..Recorder::default()
    };
    let never = CancellationToken::new();
    let result = exporter.export(&req, &mut source, &mut sink, &never, &|_, _| {});
    assert!(matches!(result, Err(PyrError::Sink(SinkErr::Disk))));
    assert_eq!((sink.next, sink.finished, sink.aborted), (256, 0, 1));
}

// TC-INT-PYR-007: bands still queued when the last tile is rendered must reach the sink.
#[test]
fn slow_sink_gets_every_band() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-PYR-007 slow sink: no adapter");
        return;
    };
    let size = (128, 1024);
    let map = identity(size);
    let output = transform(BitDepth::U8);
    let mut source = MosaicSource::new(&device, size);
    let mut sink = Recorder {
        delay: Duration::from_millis(200),
        ..Recorder::default()
    };
    let never = CancellationToken::new();
    TileExporter::new(&device, &queue)
        .export(
            &request(&map, &output, 128),
            &mut source,
            &mut sink,
            &never,
            &|_, _| {},
        )
        .unwrap();
    assert_eq!((sink.next, sink.finished, sink.aborted), (1024, 1, 0));
}

fn srgb_lab() -> impl Fn([f64; 3]) -> [f64; 3] {
    let to_xyz = mat_mul(
        &bradford_xy(D65_XY, D50_XY).unwrap(),
        &SRGB.rgb_to_xyz().unwrap(),
    );
    let white = D50_XY.to_xyz().unwrap();
    move |e| {
        let linear = e.map(|v| Transfer::Srgb.decode(v));
        xyz_to_lab(mat_vec(&to_xyz, linear), white)
    }
}

fn unit(code: &[u16]) -> [f64; 3] {
    [code[0], code[1], code[2]].map(|v| f64::from(v) / 65535.0)
}

/// Stand-in for N19: moves the image by 16 px, so every pixel depends on its halo.
struct Shift;

impl TilePost for Shift {
    fn halo_px(&self) -> u32 {
        16
    }

    fn encode(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        _: [u32; 2],
    ) -> Result<wgpu::Texture, PyrError> {
        let out = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: src.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: src.format(),
            usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let mut to = out.as_image_copy();
        to.origin = wgpu::Origin3d { x: 16, y: 16, z: 0 };
        let mut size = src.size();
        size.width -= 16;
        size.height -= 16;
        enc.copy_texture_to_texture(src.as_image_copy(), to, size);
        Ok(out)
    }
}

// TC-INT-PIPE-009 (AC-P11-13 a, REQ-P11-17): local nodes only, against one tile that holds the
// whole frame.
#[test]
fn tiles_match_the_full_frame() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-PIPE-009: no adapter");
        return;
    };
    let exporter = TileExporter::new(&device, &queue);
    let size = (1500, 1301);
    let mut source = MosaicSource::new(&device, size);
    let output = transform(BitDepth::U16);
    let lab = srgb_lab();
    let plain = identity(size);
    let warped = edited(size);
    let shift: &dyn TilePost = &Shift;
    for (map, post, sizes) in [
        (&plain, None, [512, 1024]),
        (&warped, None, [256, 512]),
        (&warped, Some(shift), [256, 512]),
    ] {
        let mut req = request(map, &output, 2048);
        req.post = post;
        let (full, stats) = export(&exporter, &mut source, &req);
        assert_eq!(stats.tiles, 1);
        let full = codes16(&full);
        assert!(full.iter().max() > full.iter().min());
        for tile in sizes {
            req.tile = tile;
            let (tiled, stats) = export(&exporter, &mut source, &req);
            assert!(stats.tiles > 1);
            let tiled = codes16(&tiled);
            assert_eq!(full.len(), tiled.len());
            let lsb = full.iter().zip(&tiled).map(|(a, b)| a.abs_diff(*b)).max();
            let de = full
                .chunks_exact(3)
                .zip(tiled.chunks_exact(3))
                .filter(|(a, b)| a != b)
                .map(|(a, b)| delta_e_2000(lab(unit(a)), lab(unit(b))))
                .fold(0.0, f64::max);
            eprintln!("TC-INT-PIPE-009 tile {tile}: max {lsb:?} LSB16, ΔE00 max {de:.6}");
            assert!(lsb <= Some(1) && de <= 0.1);
        }
    }
}

// TC-INT-PIPE-012 (AC-P11-19): 8-bit with dither, same adapter.
#[test]
fn two_runs_and_both_tile_sizes_give_the_same_8bit_hash() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-PIPE-012: no adapter");
        return;
    };
    let size = (2100, 1301);
    let mut source = MosaicSource::new(&device, size);
    let output = transform(BitDepth::U8);
    for map in [identity(size), edited(size)] {
        let hashes = [1024, 1024, 512].map(|tile| {
            // A new exporter each time, as after a restart of the app.
            let exporter = TileExporter::new(&device, &queue);
            let req = request(&map, &output, tile);
            blake3::hash(&export(&exporter, &mut source, &req).0)
        });
        assert_eq!(hashes, [hashes[0]; 3]);
    }
}

struct Rgb(LinearImage);

impl TileSource for Rgb {
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _: &mut wgpu::CommandEncoder,
        tile: &ExportTile,
    ) -> Result<wgpu::Texture, PyrError> {
        let roi = tile.source_roi;
        let mut region: Vec<[f32; 4]> = Vec::new();
        for y in roi.y..roi.y + roi.h {
            let at = (y * self.0.w + roi.x) as usize;
            region.extend_from_slice(&self.0.data[at..at + roi.w as usize]);
        }
        Ok(device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: roi.w,
                    height: roi.h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&region),
        ))
    }
}

/// Uses every part of `GeomMap`: lens, TCA, EXIF orientation, perspective, rotation, crop, scale.
fn full_map((w, h): (u32, u32), exif: u8, tca: TcaModel) -> GeomMap {
    let mut map = identity((w, h));
    map.orient = Orientation::from_exif(exif);
    let oriented = if map.orient.swaps_axes() {
        (h, w)
    } else {
        (w, h)
    };
    let (wf, hf) = (f64::from(w), f64::from(h));
    let distortion = DistortionModel::Ptlens {
        a: 0.01,
        b: -0.03,
        c: 0.005,
    };
    let (r_norm_px, r_norm_vig_px) = radius_norm(wf, hf, 1.5, 1.5, 1.5);
    map.lens = Some(LensResolved {
        s_auto: s_auto(&distortion, 1.0, wf, hf, r_norm_px),
        distortion,
        tca,
        vignette: None,
        r_norm_px,
        r_norm_vig_px,
        s_dist: 1.0,
        v_vig: 0.0,
    });
    let perspective = Perspective {
        v: 15,
        h: -10,
        rotate: 0.0,
        scale: 100,
    };
    Homography {
        h: map.h,
        h_inv: map.h_inv,
    } = perspective_homography(&perspective, oriented, None, true);
    map.crop = CropRect {
        x: 0.1,
        y: 0.1,
        w: 0.8,
        h: 0.8,
        angle_deg: 4.0,
    };
    let px = |n: u32| (f64::from(n) * 0.8 * 0.6) as u32;
    (map.out_size, map.out_scale) = ((px(oriented.0), px(oriented.1)), 0.6);
    map
}

// TC-INT-PIPE-009: tiles against the CPU reference of N17 and N18.
#[test]
fn tiles_match_the_cpu_reference() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-PIPE-009 CPU: no adapter");
        return;
    };
    let (w, h) = (601u32, 401u32);
    let wave = |t: f32| 0.3 + 0.2 * t.sin();
    let pixel = |i: u32| {
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        [wave(x / 17.0), wave(y / 13.0), wave((x + y) / 29.0), 1.0]
    };
    let image = LinearImage {
        w,
        h,
        data: (0..w * h).map(pixel).collect(),
    };
    let output = transform(BitDepth::U16);
    let lab = srgb_lab();
    let exporter = TileExporter::new(&device, &queue);
    let linear = TcaModel::Linear {
        k_r: 1.0006,
        k_b: 0.9993,
    };
    let poly = TcaModel::Poly3 {
        r: [0.0002, -0.0001, 1.0006],
        b: [-0.0002, 0.0001, 0.9993],
    };
    for (exif, tca) in [(1, TcaModel::None), (6, linear), (7, poly)] {
        let map = full_map((w, h), exif, tca);
        let want = warp_cpu(&map, &image, WarpFilter::Lanczos3).image.data;
        let mut source = Rgb(image.clone());
        let (got, stats) = export(&exporter, &mut source, &request(&map, &output, 128));
        assert!(stats.tiles > 1);
        let got = codes16(&got);
        assert_eq!(got.len(), want.len() * 3);
        let de = got
            .chunks_exact(3)
            .zip(&want)
            .map(|(g, e)| {
                let e = output.encode([e[0], e[1], e[2]]).map(f64::from);
                delta_e_2000(lab(unit(g)), lab(e))
            })
            .fold(0.0, f64::max);
        eprintln!("TC-INT-PIPE-009 EXIF {exif}: GPU tiles vs CPU ΔE00 max {de:.5}");
        assert!(de <= 0.12, "{de}"); // N17 parity limit, `geometry_warp.rs`
    }
}
