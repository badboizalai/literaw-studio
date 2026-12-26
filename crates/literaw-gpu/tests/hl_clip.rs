//! SPEC-P05 T-P05-07: `hl/hl_apply.wgsl` nhánh clip khớp công thức CPU (plan §3).
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)]

use std::future::Future;
use std::task::{Context, Poll, Waker};
use wgpu::util::DeviceExt;

const SRC: &str = concat!(
    include_str!("../shaders/hl/common.wgsl"),
    include_str!("../shaders/hl/hl_apply.wgsl"),
);

const L_MIN: f32 = 0.995;

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
}

/// binary16 → f32 (chỉ giá trị hữu hạn).
fn f16_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let man = f32::from(h & 0x3ff) / 1024.0;
    if exp == 0 {
        sign * man * 2.0_f32.powi(-14)
    } else {
        sign * (1.0 + man) * 2.0_f32.powi(exp - 15)
    }
}

/// Chạy kernel trên một hàng pixel RGBA (A = bit clip).
fn run_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    method: u32,
    px: &[[f32; 4]],
) -> Vec<[f32; 4]> {
    use wgpu::{BufferUsages as B, TextureUsages as T};
    let width = u32::try_from(px.len()).expect("width");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hl_apply"),
        source: wgpu::ShaderSource::Wgsl(SRC.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("hl_apply"),
        layout: None,
        module: &module,
        entry_point: Some("hl_apply"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    // HlParams 64 byte: clip_level, ring, field_size (w = method), roi_origin.
    let mut uni = [0_u32; 16];
    uni[..4].copy_from_slice(&[1.99_f32, L_MIN, 1.4925, L_MIN].map(f32::to_bits));
    uni[11] = method;
    let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&uni),
        usage: B::UNIFORM,
    });
    let size = wgpu::Extent3d {
        width,
        height: 1,
        depth_or_array_layers: 1,
    };
    let texture = |format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    // Nguồn rgba32float để không phải mã hóa f16 (textureLoad không cần lọc).
    let src = texture(
        wgpu::TextureFormat::Rgba32Float,
        T::TEXTURE_BINDING | T::COPY_DST,
    );
    queue.write_texture(
        src.as_image_copy(),
        bytemuck::cast_slice(px),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: None,
            rows_per_image: None,
        },
        size,
    );
    let dst = texture(
        wgpu::TextureFormat::Rgba16Float,
        T::STORAGE_BINDING | T::COPY_SRC,
    );
    let field = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: T::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let (src_view, field_view, dst_view) = (view(&src), view(&field), view(&dst));
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&src_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&field_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&dst_view),
            },
        ],
    });
    let row = (width * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row),
        usage: B::MAP_READ | B::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(width.div_ceil(16), 1, 1);
    }
    enc.copy_texture_to_buffer(
        dst.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    rx.recv().expect("map callback").expect("map");
    let data = readback.slice(..).get_mapped_range().expect("mapped");
    let half: &[u16] = bytemuck::cast_slice(&data[..px.len() * 8]);
    half.chunks_exact(4)
        .map(|c| [0, 1, 2, 3].map(|i| f16_to_f32(c[i])))
        .collect()
}

#[test]
fn hl_apply_wgsl_validates() {
    let module = naga::front::wgsl::parse_str(SRC).expect("WGSL parse");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("WGSL validate");
    assert!(module.entry_points.iter().any(|e| e.name == "hl_apply"));
}

// TC-UNIT-TONE-001 (GPU): clip — A ≠ 0 ⇒ min(x, L_min); A = 0 và `off` giữ nguyên.
#[test]
fn hl_apply_clip_matches_cpu_formula() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP hl_apply_clip_matches_cpu_formula: không có adapter wgpu");
        return;
    };
    // Giá trị biểu diễn chính xác được bằng f16.
    let px: Vec<[f32; 4]> = (0..40_u16)
        .map(|i| [1.75, 0.5, 1.25, f32::from(i % 8)])
        .collect();
    for method in [0, 1] {
        for (i, (got, src)) in run_gpu(&device, &queue, method, &px)
            .iter()
            .zip(&px)
            .enumerate()
        {
            let mut want = *src;
            if method == 1 && src[3] > 0.0 {
                want = [
                    src[0].min(L_MIN),
                    src[1].min(L_MIN),
                    src[2].min(L_MIN),
                    src[3],
                ];
            }
            for (g, w) in got.iter().zip(want) {
                assert!((g - w).abs() <= 5e-4, "method={method} px={i}: {got:?}");
            }
        }
    }
}
