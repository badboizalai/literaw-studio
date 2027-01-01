//! Upload ‖ compute ‖ readback over two GPU slots, and a ring of two row bands to the sink
//! (REQ-P11-16, plan §2.6).

use std::collections::VecDeque;
use std::future::Future;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use literaw_gpu::nodes::demosaic::wgpu;
use literaw_gpu::nodes::geometry::Warp;
use literaw_gpu::nodes::output::Output;
use tokio_util::sync::CancellationToken;
use tracing::{debug_span, field, info_span};

use super::{ExportRender, ExportStats, PyrError, RowInfo, RowSink, SinkErr, TileSource};
use crate::geom::{GeomConsts, GeomMap, WarpParamsGpu};
use crate::graph::Roi;
use crate::optics::{DistortionModel, TcaModel};
use crate::tiles::{ExportTile, plan_export_tiles};

/// Tiles on the GPU at once: tile n computes while n+1 uploads and n−1 is read back.
const SLOTS: usize = 2;
/// Row bands in RAM: one fills while the sink takes the other.
const BANDS: usize = 2;
/// Source pixels per tile. A 1024² tile at 1:1 with the N04N halo needs 1.7 M; the demosaic uses
/// about 56 B/px, so two tiles in flight stay below the 0.45 GB of REQ-P11-16.
const MAX_SOURCE_PX: u64 = 1 << 21;
const MIN_TILE: u32 = 128;
/// How often a wait for the GPU looks at the cancel token (REQ-P11-20: ≤ 200 ms).
const CANCEL_POLL: Duration = Duration::from_millis(50);

/// Compiled N17 and N18 of one device. Reuse it for every image of a job.
pub struct TileExporter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    warp: Warp,
    output: Output,
}

struct Band {
    y: u32,
    height: u32,
    rows: Vec<u8>,
}

struct InFlight {
    tile: ExportTile,
    buffer: wgpu::Buffer,
    submission: Option<wgpu::SubmissionIndex>,
    mapped: Receiver<Result<(), wgpu::BufferAsyncError>>,
}

/// Fixed for one export.
struct Job<'a> {
    req: &'a ExportRender<'a>,
    warp: WarpParamsGpu,
    info: RowInfo,
    cancel: &'a CancellationToken,
    progress: &'a dyn Fn(u32, u32),
    total: u32,
}

/// The exporter's ends of the two channels to the sink thread.
struct Ring {
    full: SyncSender<Band>,
    free: Receiver<Vec<u8>>,
}

#[derive(Default)]
struct Peaks {
    vram: Option<u64>,
    ram: u64,
}

impl TileExporter {
    #[must_use]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            device: device.clone(),
            queue: queue.clone(),
            warp: Warp::new(device),
            output: Output::new(device, queue),
        }
    }

    /// Renders `req` and pushes bands as high as a tile, top to bottom, on a thread of its own.
    /// `progress(done, total)` runs after each tile. A cancel takes effect at the next tile, or
    /// after the `push_band` that is running.
    ///
    /// Calls [`RowSink::abort`] once on every error, including device loss.
    ///
    /// # Errors
    /// Cancelled, out of memory, device lost, or a failure of the sink, the source or a node.
    pub fn export(
        &self,
        req: &ExportRender<'_>,
        source: &mut dyn TileSource,
        sink: &mut dyn RowSink,
        cancel: &CancellationToken,
        progress: &dyn Fn(u32, u32),
    ) -> Result<ExportStats, PyrError> {
        let span = info_span!(
            "export.render",
            sessionId = req.session,
            tiles = field::Empty,
            ms = field::Empty
        );
        let _entered = span.enter();
        let result = self.run(req, source, sink, cancel, progress);
        match &result {
            Ok(stats) => {
                span.record("tiles", stats.tiles);
                span.record("ms", stats.render_ms);
            }
            Err(_) => sink.abort(),
        }
        result
    }

    fn run(
        &self,
        req: &ExportRender<'_>,
        source: &mut dyn TileSource,
        sink: &mut dyn RowSink,
        cancel: &CancellationToken,
        progress: &dyn Fn(u32, u32),
    ) -> Result<ExportStats, PyrError> {
        if cancel.is_cancelled() {
            return Err(PyrError::Cancelled);
        }
        let start = Instant::now();
        let bits = match req.output.params([0; 2]).out_bits {
            8 => 8,
            16 => 16,
            bits => return Err(PyrError::Render(format!("{bits}-bit rows"))),
        };
        let warp = warp_params(req.map)?;
        let (tile_size, tiles) = plan(req);
        let (width, height) = req.map.out_size;
        let info = RowInfo {
            width,
            height,
            channels: 3,
            bits,
        };
        let total = u32::try_from(tiles.len()).unwrap_or(u32::MAX);
        if total == 0 {
            return Err(PyrError::Render("empty output".into()));
        }
        sink.begin(info)?;
        let job = Job {
            req,
            warp,
            info,
            cancel,
            progress,
            total,
        };

        let (full, bands) = sync_channel::<Band>(BANDS);
        let (recycle, free) = sync_channel(BANDS);
        for _ in 0..BANDS {
            // Never blocks: the channel holds BANDS.
            let _ = recycle.send(Vec::new());
        }
        let out = &mut *sink;
        let peaks = std::thread::scope(|scope| {
            let writer = scope.spawn(move || {
                for Band { y, height, rows } in bands {
                    if cancel.is_cancelled() {
                        break;
                    }
                    debug_span!("export.write").in_scope(|| out.push_band(y, height, &rows))?;
                    // Fails once the last tile is rendered; queued bands must still be written.
                    let _ = recycle.send(rows);
                }
                Ok(())
            });
            let ring = Ring { full, free };
            let rendered = self.render(&job, tile_size, &tiles, source, &ring);
            drop(ring); // ends the writer
            let written = writer
                .join()
                .unwrap_or_else(|_| Err(SinkErr::Io("sink panicked".into())));
            // A dead writer also stops the renderer, so its error is the cause.
            written?;
            rendered
        })?;
        if cancel.is_cancelled() {
            return Err(PyrError::Cancelled);
        }
        let render_ms = u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX);
        sink.finish()?;
        Ok(ExportStats {
            tiles: total,
            tile_size,
            render_ms,
            vram_peak: peaks.vram,
            ram_peak_extra: peaks.ram,
        })
    }

    fn render(
        &self,
        job: &Job<'_>,
        tile_size: u32,
        tiles: &[ExportTile],
        source: &mut dyn TileSource,
        ring: &Ring,
    ) -> Result<Peaks, PyrError> {
        let base = self.allocated();
        let texel = 4 * u32::from(job.info.bits / 8);
        let slot_bytes = u64::from(stride(tile_size.min(job.info.width), texel))
            * u64::from(tile_size.min(job.info.height));
        let mut idle: Vec<_> = (0..SLOTS)
            .map(|_| {
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("export readback"),
                    size: slot_bytes,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
            .collect();
        let row = u64::from(job.info.width) * u64::from(texel / 4 * 3);
        let mut peaks = Peaks {
            vram: None,
            ram: SLOTS as u64 * slot_bytes
                + BANDS as u64 * row * u64::from(tile_size.min(job.info.height)),
        };

        let mut in_flight = VecDeque::with_capacity(SLOTS);
        let mut rows = Vec::new();
        let mut done = 0;
        let mut pending = tiles.iter();
        loop {
            if job.cancel.is_cancelled() {
                return Err(PyrError::Cancelled);
            }
            if let Some(buffer) = idle.pop()
                && let Some(tile) = pending.next()
            {
                in_flight.push_back(self.submit(job, tile, source, buffer)?);
                if let (Some(base), Some(now)) = (base, self.allocated()) {
                    peaks.vram = peaks.vram.max(Some(now.saturating_sub(base)));
                }
                continue;
            }
            let Some(oldest) = in_flight.pop_front() else {
                return Ok(peaks);
            };
            idle.push(self.collect(job, oldest, &mut rows, ring)?);
            done += 1;
            (job.progress)(done, job.total);
        }
    }

    fn allocated(&self) -> Option<u64> {
        self.device
            .generate_allocator_report()
            .map(|report| report.total_allocated_bytes)
    }

    /// Upload and compute. The queue copies the uploads now, while the previous tile renders.
    fn submit(
        &self,
        job: &Job<'_>,
        tile: &ExportTile,
        source: &mut dyn TileSource,
        buffer: wgpu::Buffer,
    ) -> Result<InFlight, PyrError> {
        let (device, req) = (&self.device, job.req);
        let node = |e: &dyn std::error::Error| PyrError::Render(e.to_string());
        // Without a scope wgpu panics on out of memory.
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("export tile"),
        });
        let src = debug_span!("export.source")
            .in_scope(|| source.encode(device, &self.queue, &mut enc, tile))?;
        let roi = tile.source_roi;
        if (src.width(), src.height()) != (roi.w, roi.h) {
            return Err(PyrError::Render("source tile has the wrong size".into()));
        }
        let Roi { x, y, w, h } = tile.tile.with_halo;
        let warped = self
            .warp
            .encode(
                device,
                &mut enc,
                &src,
                &job.warp,
                [roi.x, roi.y],
                [x, y, w, h],
            )
            .map_err(|e| node(&e))?;
        // The tile origin keeps the dither on absolute output coordinates (REQ-P11-22).
        let params = req.output.params([x, y]);
        let mut out = self
            .output
            .encode(device, &mut enc, &warped.texture, req.lut, &params)
            .map_err(|e| node(&e))?;
        if let Some(post) = req.post {
            out = post.encode(device, &mut enc, &out, [x, y])?;
        }

        let core = tile.tile.core;
        let mut from = out.as_image_copy();
        from.origin = wgpu::Origin3d {
            x: core.x - x,
            y: core.y - y,
            z: 0,
        };
        enc.copy_texture_to_buffer(
            from,
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride(core.w, 4 * u32::from(job.info.bits / 8))),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: core.w,
                height: core.h,
                depth_or_array_layers: 1,
            },
        );
        let submission = self.queue.submit([enc.finish()]);
        let (tx, mapped) = sync_channel(1);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                // The receiver is gone after a cancel.
                let _ = tx.send(result);
            });
        // Native backends resolve the scope at once.
        let error = std::pin::pin!(oom.pop()).poll(&mut Context::from_waker(Waker::noop()));
        if matches!(error, Poll::Ready(Some(_))) {
            return Err(PyrError::OutOfMemory);
        }
        Ok(InFlight {
            tile: *tile,
            buffer,
            submission,
            mapped,
        })
    }

    /// Readback: copies the tile into its band and sends the band after its last tile.
    fn collect(
        &self,
        job: &Job<'_>,
        tile: InFlight,
        rows: &mut Vec<u8>,
        ring: &Ring,
    ) -> Result<wgpu::Buffer, PyrError> {
        let gpu = debug_span!("export.gpu_wait").entered();
        loop {
            match self.device.poll(wgpu::PollType::Wait {
                submission_index: tile.submission.clone(),
                timeout: Some(CANCEL_POLL),
            }) {
                Ok(_) => break,
                Err(wgpu::PollError::Timeout) if job.cancel.is_cancelled() => {
                    return Err(PyrError::Cancelled);
                }
                Err(wgpu::PollError::Timeout) => {}
                Err(_) => return Err(PyrError::DeviceLost),
            }
        }
        drop(gpu);
        // A valid buffer only fails to map when the device is gone.
        if !matches!(tile.mapped.try_recv(), Ok(Ok(()))) {
            return Err(PyrError::DeviceLost);
        }

        let core = tile.tile.tile.core;
        let sample = usize::from(job.info.bits / 8);
        let band_row = job.info.width as usize * 3 * sample;
        if core.x == 0 {
            // Fails only when the writer has stopped; `run` reports why.
            *rows = ring.free.recv().map_err(|_| PyrError::Cancelled)?;
            rows.resize(band_row * core.h as usize, 0);
        }
        {
            let mapped = tile
                .buffer
                .slice(..)
                .get_mapped_range()
                .map_err(|_| PyrError::DeviceLost)?;
            let from = core.x as usize * 3 * sample;
            let len = core.w as usize * 3 * sample;
            let src_row = stride(core.w, 4 * u32::from(job.info.bits / 8)) as usize;
            for (dst, src) in rows
                .chunks_exact_mut(band_row)
                .zip(mapped.chunks_exact(src_row))
            {
                let dst = &mut dst[from..from + len];
                if sample == 1 {
                    drop_alpha::<4, 3>(src, dst);
                } else {
                    drop_alpha::<8, 6>(src, dst);
                }
            }
        }
        tile.buffer.unmap();
        if core.x + core.w == job.info.width {
            let band = Band {
                y: core.y,
                height: core.h,
                rows: std::mem::take(rows),
            };
            ring.full.send(band).map_err(|_| PyrError::Cancelled)?;
        }
        Ok(tile.buffer)
    }
}

/// RGBA → RGB; `RGBA` and `RGB` are bytes per pixel.
fn drop_alpha<const RGBA: usize, const RGB: usize>(src: &[u8], dst: &mut [u8]) {
    for (d, s) in dst.chunks_exact_mut(RGB).zip(src.chunks_exact(RGBA)) {
        d.copy_from_slice(&s[..RGB]);
    }
}

fn stride(width: u32, texel: u32) -> u32 {
    (width * texel).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

/// Tiles of the output, halved from `req.tile` until each source region fits `MAX_SOURCE_PX`.
/// The result does not depend on the tile size (REQ-P11-22).
fn plan(req: &ExportRender<'_>) -> (u32, Vec<ExportTile>) {
    let post_halo = req.post.map_or(0, super::TilePost::halo_px);
    let mut size = req.tile.max(MIN_TILE);
    loop {
        let (_, tiles) =
            plan_export_tiles(req.map, size, post_halo, req.pre_n17_halo, req.heal_ops);
        let fits =
            |t: &ExportTile| u64::from(t.source_roi.w) * u64::from(t.source_roi.h) <= MAX_SOURCE_PX;
        if size / 2 < MIN_TILE || tiles.iter().all(fits) {
            return (size, tiles);
        }
        size /= 2;
    }
}

/// N17 uniform with Lanczos-3 (DEC-046). `h_inv` moves to the centre of O:
/// `T_c⁻¹ · H⁻¹ · T_c` in f64 (contract `geom_uniforms.wgsl`).
#[allow(clippy::cast_possible_truncation)] // f64 → f32 uniform
fn warp_params(map: &GeomMap) -> Result<WarpParamsGpu, PyrError> {
    let (w, h) = map.src_size;
    if w > 0xffff || h > 0xffff {
        return Err(PyrError::Render("source image is too large".into()));
    }
    let (sw, sh) = (f64::from(w), f64::from(h));
    let (wo, ho) = if map.orient.swaps_axes() {
        (sh, sw)
    } else {
        (sw, sh)
    };
    let (cx, cy) = (wo / 2.0, ho / 2.0);
    let mut inv = map.h_inv;
    for row in &mut inv {
        row[2] += row[0] * cx + row[1] * cy;
    }
    let last = inv[2];
    for (row, c) in inv.iter_mut().zip([cx, cy]) {
        for (a, b) in row.iter_mut().zip(last) {
            *a -= c * b;
        }
    }

    let vec4 = |v: [f64; 4]| v.map(|x| x as f32);
    let orient = map.orient.m.map(|row| row.map(f32::from));
    let crop = &map.crop;
    let (sin, cos) = crop.angle_deg.to_radians().sin_cos();
    let mut p: WarpParamsGpu = bytemuck::Zeroable::zeroed();
    p.crop_center = [
        ((crop.x + crop.w / 2.0) * wo) as f32,
        ((crop.y + crop.h / 2.0) * ho) as f32,
    ];
    p.crop_half = [(crop.w * cx) as f32, (crop.h * cy) as f32];
    p.out_size = [
        f64::from(map.out_size.0) as f32,
        f64::from(map.out_size.1) as f32,
    ];
    (p.cos_t, p.sin_t) = (cos as f32, sin as f32);
    p.h_inv = std::array::from_fn(|j| vec4([inv[0][j], inv[1][j], inv[2][j], 0.0]));
    p.orient_inv = [orient[0][0], orient[1][0], orient[0][1], orient[1][1]];
    p.o_center = [cx as f32, cy as f32];
    p.c_center = [(sw / 2.0) as f32, (sh / 2.0) as f32];
    (p.r_norm, p.s_auto) = (1.0, 1.0);
    if let Some(lens) = &map.lens {
        (p.r_norm, p.s_auto) = (lens.r_norm_px as f32, lens.s_auto as f32);
        p.dist_s = lens.s_dist as f32;
        (p.dist_model, p.dist_coef) = match lens.distortion {
            DistortionModel::None => (0, [0.0; 4]),
            DistortionModel::Ptlens { a, b, c } => (1, vec4([a, b, c, 0.0])),
            DistortionModel::Poly3 { k1 } => (2, vec4([k1, 0.0, 0.0, 0.0])),
            DistortionModel::Poly5 { k1, k2 } => (3, vec4([k1, k2, 0.0, 0.0])),
        };
        (p.tca_model, p.tca_r, p.tca_b) = match lens.tca {
            TcaModel::None => (0, [0.0; 4], [0.0; 4]),
            TcaModel::Linear { k_r, k_b } => {
                (1, vec4([k_r, 0.0, 0.0, 0.0]), vec4([k_b, 0.0, 0.0, 0.0]))
            }
            TcaModel::Poly3 { r, b } => (
                2,
                vec4([r[0], r[1], r[2], 0.0]),
                vec4([b[0], b[1], b[2], 0.0]),
            ),
        };
    }
    p.filter_mode = 1;
    p.support = GeomConsts::LANCZOS_MAX_RADIUS_PX;
    p.src_w_h = w | (h << 16);
    Ok(p)
}
