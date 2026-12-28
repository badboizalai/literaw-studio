//! Shared by `tile_export.rs` and the `export_render` bench: device, geometry and a synthetic RAW.

#![allow(
    dead_code, // each target uses a part
    clippy::cast_possible_truncation,
    clippy::unwrap_used
)]

use std::future::Future;
use std::sync::OnceLock;
use std::task::{Context, Poll, Waker};

use literaw_core::export::{PyrError, TileSource};
use literaw_core::geom::frames::Homography;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::nodes::demosaic::{AlgoParams, DemosaicParams};
use literaw_core::tiles::ExportTile;
use literaw_gpu::nodes::demosaic::{Finalize, Normalize, Rcd, wgpu};
use rayon::prelude::*;

pub fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
            return result;
        }
        std::thread::yield_now();
    }
}

/// A new device per call, so allocator reports of parallel tests do not mix. One instance per
/// process: creating Vulkan instances from several threads can crash the loader.
pub fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    static ADAPTER: OnceLock<Option<wgpu::Adapter>> = OnceLock::new();
    let adapter = ADAPTER
        .get_or_init(|| {
            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let adapter =
                block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
            eprintln!("adapter: {:?}", adapter.get_info());
            Some(adapter)
        })
        .as_ref()?;
    let device = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }));
    Some(device.unwrap())
}

pub fn identity(src_size: (u32, u32)) -> GeomMap {
    let Homography { h, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size,
        out_size: src_size,
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(1),
        h,
        h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    }
}

const RCD_HALO: u32 = 8;

/// RGGB mosaic held in RAM. Every tile uploads only its own region, then runs N01 and N04 (RCD).
pub struct MosaicSource {
    size: (u32, u32),
    mosaic: Vec<u16>,
    normalize: Normalize,
    rcd: Rcd,
    finalize: Finalize,
}

impl MosaicSource {
    pub fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let mut mosaic = vec![0u16; size.0 as usize * size.1 as usize];
        mosaic
            .par_chunks_exact_mut(size.0 as usize)
            .zip(0..size.1)
            .for_each(|(row, y)| {
                for (v, x) in row.iter_mut().zip(0u32..) {
                    // Gradients, hard 24 px blocks and pseudo-random noise.
                    let block = ((x / 24 + y / 24) % 5) * 1500;
                    let noise = (x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77)) >> 24;
                    *v = (600 + x % 4096 + y % 3000 + block + noise) as u16;
                }
            });
        Self {
            size,
            mosaic,
            normalize: Normalize::new(device),
            rcd: Rcd::new(device),
            finalize: Finalize::new(device),
        }
    }
}

impl TileSource for MosaicSource {
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        tile: &ExportTile,
    ) -> Result<wgpu::Texture, PyrError> {
        let roi = tile.source_roi;
        // An even origin keeps the CFA phase; past the image edge N01 mirrors.
        let x0 = roi.x.saturating_sub(RCD_HALO) & !1;
        let y0 = roi.y.saturating_sub(RCD_HALO) & !1;
        let x1 = (roi.x + roi.w + RCD_HALO).min(self.size.0);
        let y1 = (roi.y + roi.h + RCD_HALO).min(self.size.1);
        let mut region = Vec::with_capacity(((x1 - x0) * (y1 - y0)) as usize);
        for y in y0..y1 {
            let row = y as usize * self.size.0 as usize;
            region.extend_from_slice(&self.mosaic[row + x0 as usize..row + x1 as usize]);
        }
        let image_size = [x1 - x0, y1 - y0];
        let raw = self
            .normalize
            .upload(device, queue, &region, (image_size[0], image_size[1]))
            .unwrap();
        let halo = RCD_HALO.cast_signed();
        let params = DemosaicParams {
            tile_origin: [
                (roi.x - x0).cast_signed() - halo,
                (roi.y - y0).cast_signed() - halo,
            ],
            tile_size: [roi.w + 2 * RCD_HALO, roi.h + 2 * RCD_HALO],
            image_size,
            core_origin: [RCD_HALO; 2],
            core_size: [roi.w, roi.h],
            cfa_period: 2,
            algo: 2,
            black: [[512.0; 4]; 9],
            inv_range: [[1.0 / 15871.0; 4]; 9],
            cfa: [[0, 1, 1, 2]; 9],
            wb_ref: [1.0; 4],
        };
        let algo = AlgoParams {
            eps: 1e-5,
            clip_frac: 0.995,
            green_clamp: 0.25,
            decide_tau: 0.1,
            homog_k: 8.0,
            select_frac: 0.875,
            n_dirs: 0,
            pass_index: 0,
        };
        let mosaic = self.normalize.encode(device, enc, &raw, &params).unwrap();
        let rgb = self
            .rcd
            .encode(device, enc, &mosaic, &params, &algo)
            .unwrap();
        let padded = self
            .finalize
            .encode(device, enc, &rgb, &mosaic, &params, &algo)
            .unwrap();
        let core = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("demosaiced region"),
            size: wgpu::Extent3d {
                width: roi.w,
                height: roi.h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: padded.format(),
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let mut from = padded.as_image_copy();
        from.origin = wgpu::Origin3d {
            x: RCD_HALO,
            y: RCD_HALO,
            z: 0,
        };
        enc.copy_texture_to_texture(from, core.as_image_copy(), core.size());
        Ok(core)
    }
}
