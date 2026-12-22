//! Tiện ích chung cho test GPU demosaic: device, uniform, readback.

use literaw_core::nodes::demosaic::DemosaicParams;
use literaw_core::nodes::demosaic::normalize::RawMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::tile::TileRect;
use std::future::Future;
use std::task::{Context, Poll, Waker};

pub const XTRANS: Cfa = Cfa::XTrans([
    [1, 2, 1, 1, 0, 1],
    [0, 1, 0, 2, 1, 2],
    [1, 2, 1, 1, 0, 1],
    [1, 0, 1, 1, 2, 1],
    [2, 1, 2, 0, 1, 0],
    [1, 0, 1, 1, 2, 1],
]);

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

pub fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    eprintln!("adapter: {:?}", adapter.get_info());
    block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .ok()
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

/// Đọc texture float 32-bit (`r32float`/`rgba32float`) về CPU, các kênh xen kẽ.
pub fn readback(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture) -> Vec<f32> {
    let (w, h) = (tex.width(), tex.height());
    let used = w * tex.format().block_copy_size(None).expect("texel size");
    let row = used.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row) * u64::from(h),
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
