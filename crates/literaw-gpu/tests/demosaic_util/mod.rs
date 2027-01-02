//! Tiện ích chung cho test GPU demosaic: device, uniform, readback, SYN-CHART → mosaic.

// Mỗi tệp test chỉ dùng một phần.
#![allow(dead_code, clippy::cast_sign_loss)]

use literaw_core::nodes::demosaic::normalize::RawMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::tile::{Roi, TileRect};
use literaw_core::nodes::demosaic::{AlgoParams, DemosaicParams};
use std::future::Future;
use std::sync::OnceLock;
use std::task::{Context, Poll, Waker};

pub const XTRANS: Cfa = Cfa::XTrans([
    [1, 2, 1, 1, 0, 1],
    [0, 1, 0, 2, 1, 2],
    [1, 2, 1, 1, 0, 1],
    [1, 0, 1, 1, 2, 1],
    [2, 1, 2, 0, 1, 0],
    [1, 0, 1, 1, 2, 1],
]);

pub const BLACK: [f32; 36] = [1024.0; 36];
pub const WHITE: f32 = 16383.0;
pub const WB: [f32; 3] = [1.9, 1.0, 1.6];
/// Hằng số contract `demosaic_uniforms.wgsl`, M1.
pub const ALGO: AlgoParams = AlgoParams {
    eps: 1e-5,
    clip_frac: 0.995,
    green_clamp: 0.25,
    decide_tau: 0.1,
    homog_k: 8.0,
    select_frac: 0.875,
    n_dirs: 4,
    pass_index: 0,
};

pub fn raw<'a>(mosaic: &'a [u16], n: u32, cfa: &'a Cfa) -> RawMosaic<'a> {
    RawMosaic {
        mosaic,
        width: n,
        height: n,
        cfa,
        black_per_cfa: &BLACK[..(cfa.period_u32() * cfa.period_u32()) as usize],
        white: WHITE,
        wb_ref: WB,
    }
}

/// Re-mosaic ảnh RGB (đã cân bằng trắng) thành mức cảm biến u16.
pub fn to_mosaic(rgb: &[[f32; 3]], n: u32, cfa: &Cfa) -> Vec<u16> {
    (0..n * n)
        .map(|i| {
            let c = usize::from(cfa.color_at(i / n, i % n));
            (rgb[i as usize][c] / WB[c] * (WHITE - BLACK[0]) + BLACK[0]).round() as u16
        })
        .collect()
}

pub fn full(n: u32) -> Roi {
    Roi {
        x: 0,
        y: 0,
        w: n,
        h: n,
    }
}

/// Chart màu hoá (chroma theo vị trí) để parity không chỉ đo trên ảnh xám.
pub fn tint(mut img: Vec<[f32; 3]>, n: u32) -> Vec<[f32; 3]> {
    for (i, p) in img.iter_mut().enumerate() {
        let x = (i as u32 % n) as f32 / n as f32;
        let y = (i as u32 / n) as f32 / n as f32;
        *p = [p[0] * (0.4 + 0.6 * x), p[1] * 0.8, p[2] * (1.0 - 0.7 * y)];
    }
    img
}

pub fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

/// Một device cho cả tiến trình test. Vulkan loader (1.4.341) duyệt danh sách instance toàn cục
/// không khóa trong `vkSetDebugUtilsObjectNameEXT`: tạo instance ở luồng khác lúc đó ⇒ SIGSEGV.
pub fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    static GPU: OnceLock<Option<(wgpu::Device, wgpu::Queue)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle().with_env());
        let adapter =
            block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        eprintln!("adapter: {:?}", adapter.get_info());
        block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .ok()
    })
    .clone()
}

pub fn params(raw: &RawMosaic<'_>, tile: &TileRect) -> DemosaicParams {
    let period = raw.cfa.period_u32();
    let mut p: DemosaicParams = bytemuck::Zeroable::zeroed();
    p.tile_origin = tile.tile_origin();
    p.tile_size = tile.padded_extent();
    p.image_size = [raw.width, raw.height];
    p.cfa_period = period;
    for (i, &black) in raw.black_per_cfa.iter().enumerate() {
        let range = raw.white - black;
        p.black[i / 4][i % 4] = black;
        p.inv_range[i / 4][i % 4] = if range > 0.0 { range.recip() } else { 0.0 };
        let i32_ = i as u32;
        p.cfa[i / 4][i % 4] = u32::from(raw.cfa.color_at(i32_ / period, i32_ % period));
    }
    p.wb_ref = [raw.wb_ref[0], raw.wb_ref[1], raw.wb_ref[2], 1.0];
    p
}

/// binary16 → f32 cho giá trị hữu hạn không âm; Inf, NaN và số âm thành số > 65504.
fn f16(v: u16) -> f32 {
    let (e, m) = (i32::from(v >> 10), f32::from(v & 0x3ff));
    if e == 0 {
        m * 2f32.powi(-24)
    } else {
        (1.0 + m / 1024.0) * 2f32.powi(e - 15)
    }
}

/// Đọc texture `rgba16float` về CPU, các kênh xen kẽ.
pub fn read_f16(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture) -> Vec<f32> {
    let used = tex.width() * 8;
    let row = used.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row) * u64::from(tex.height()),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        tex.size(),
    );
    queue.submit([enc.finish()]);
    buf.slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let view = buf.slice(..).get_mapped_range().expect("mapped");
    view.chunks_exact(row as usize)
        .flat_map(|r| bytemuck::cast_slice::<u8, u16>(&r[..used as usize]))
        .map(|&v| {
            if v >> 15 == 0 {
                f16(v)
            } else {
                -f16(v & 0x7FFF)
            }
        })
        .collect()
}

/// Đọc texture float 32-bit (`r32float`/`rgba32float`) về CPU, các kênh xen kẽ, lần lượt từng layer.
pub fn readback(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture) -> Vec<f32> {
    let (w, h) = (tex.width(), tex.height());
    let rows = h * tex.depth_or_array_layers();
    let used = w * tex.format().block_copy_size(None).expect("texel size");
    let row = used.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row) * u64::from(rows),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(h),
            },
        },
        tex.size(),
    );
    queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    rx.recv().expect("map callback").expect("map");
    let view = buf.slice(..).get_mapped_range().expect("mapped");
    view.chunks_exact(row as usize)
        .flat_map(|r| bytemuck::cast_slice::<u8, f32>(&r[..used as usize]).to_vec())
        .collect()
}
