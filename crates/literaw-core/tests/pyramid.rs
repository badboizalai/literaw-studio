//! SPEC-P11 T-P11-02 — downsample 2× (CPU tham chiếu, WGSL) và `PreviewPyramid`.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::default_trait_access,
    clippy::expect_used
)]

use literaw_core::pyramid::{LinearImage, PreviewPyramid, PyramidError, downsample2x};

/// Giá trị k/256 trong [0, 4): biểu diễn chính xác ở f16, có vùng HDR > 1.
fn image(w: u32, h: u32) -> LinearImage {
    let data = (0..w * h)
        .map(|i| std::array::from_fn(|c| ((i * 37 + c as u32 * 251) % 1024) as f32 / 256.0))
        .collect();
    LinearImage { w, h, data }
}

/// Tham chiếu f64 độc lập: trung bình 2×2, cạnh lẻ lặp biên.
fn assert_box_average(src: &LinearImage, dst: &LinearImage, tol: f64) {
    assert_eq!((dst.w, dst.h), (src.w.div_ceil(2), src.h.div_ceil(2)));
    assert_eq!(dst.data.len(), (dst.w * dst.h) as usize);
    for y in 0..dst.h {
        for x in 0..dst.w {
            for c in 0..4 {
                let mut sum = 0.0_f64;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let sx = (2 * x + dx).min(src.w - 1);
                    let sy = (2 * y + dy).min(src.h - 1);
                    sum += f64::from(src.data[(sy * src.w + sx) as usize][c]);
                }
                let got = f64::from(dst.data[(y * dst.w + x) as usize][c]);
                let want = sum / 4.0;
                // RGBA16F chỉ giữ độ chính xác tương đối (ulp 1/512 ở [2,4)): tuyệt đối tới 1,0, tương đối cho HDR.
                assert!(
                    (got - want).abs() <= tol * want.max(1.0),
                    "({x},{y})[{c}]: {got} != {want}"
                );
            }
        }
    }
}

// TC-UNIT-PYR-001
#[test]
fn levels_have_ceil_dims_and_linear_box_average() {
    for (w, h) in [(64, 48), (61, 35), (1, 1), (1, 9)] {
        let l0 = image(w, h);
        let mut p = PreviewPyramid::new(w, h);
        p.build_from(0, &l0).expect("build");
        let mut prev = &l0;
        for k in 1..=4_u8 {
            let lv = p.level(k).expect("level");
            assert_eq!((lv.w, lv.h), (w.div_ceil(1 << k), h.div_ceil(1 << k)));
            assert_eq!(p.dims(k), (lv.w, lv.h));
            assert_box_average(prev, lv, 1e-3);
            prev = lv;
        }
    }
    assert_eq!(PreviewPyramid::new(6000, 4000).dims(4), (375, 250));
}

// TC-UNIT-PYR-001
#[test]
fn l0_is_never_resident_and_trim_frees_levels() {
    let mut p = PreviewPyramid::new(64, 48);
    p.build_from(0, &image(64, 48)).expect("build");
    assert!(!p.has_level(0));
    assert_eq!(p.resident_bytes(), (32 * 24 + 16 * 12 + 8 * 6 + 4 * 3) * 16);
    p.trim(3);
    assert!(!p.has_level(1) && !p.has_level(2) && p.has_level(3) && p.has_level(4));
    assert_eq!(p.resident_bytes(), (8 * 6 + 4 * 3) * 16);
}

// TC-UNIT-PYR-001
#[test]
fn build_from_half_size_replaces_pyramid_and_rejects_bad_source() {
    let mut p = PreviewPyramid::new(61, 35);
    let half = image(31, 18);
    p.build_from(1, &half).expect("build");
    assert_eq!(p.level(1), Some(&half));
    assert_eq!(p.level(2), Some(&downsample2x(&half)));
    assert!(p.has_level(4));
    p.build_from(3, &image(8, 5)).expect("build");
    assert!(!p.has_level(1) && !p.has_level(2) && p.has_level(4));

    let bad = p.build_from(1, &image(30, 17));
    assert_eq!(bad, Err(PyramidError::SizeMismatch(1)));
    assert_eq!(p.build_from(5, &half), Err(PyramidError::InvalidLevel(5)));
    assert!(p.has_level(3), "lỗi không được phá pyramid hiện có");
}

// TC-UNIT-PYR-001 — GPU so với tham chiếu f64 (sai số ≤ 1e-3 × max(1, giá trị)).
#[test]
fn wgsl_downsample_matches_f64_reference() {
    let Some(gpu) = gpu::Gpu::new() else {
        eprintln!("SKIP wgsl_downsample_matches_f64_reference: không có adapter wgpu");
        return;
    };
    for (w, h) in [(64, 48), (61, 35), (1, 9), (257, 3)] {
        let mut src = image(w, h);
        for _ in 1..=4 {
            let dst = gpu.downsample(&src);
            assert_box_average(&src, &dst, 1e-3);
            src = dst;
        }
    }
}

mod gpu {
    use literaw_core::pyramid::LinearImage;
    use std::future::Future;
    use std::task::{Context, Poll, Waker};

    /// Future của wgpu native hoàn tất ngay, không cần executor.
    fn block_on<F: Future>(f: F) -> F::Output {
        let mut f = std::pin::pin!(f);
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }

    pub struct Gpu {
        device: wgpu::Device,
        queue: wgpu::Queue,
        layout: wgpu::BindGroupLayout,
        pipeline: wgpu::ComputePipeline,
    }

    impl Gpu {
        pub fn new() -> Option<Self> {
            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let adapter = block_on(instance.request_adapter(&Default::default())).ok()?;
            eprintln!("adapter: {:?}", adapter.get_info());
            let (device, queue) = block_on(adapter.request_device(&Default::default())).ok()?;
            let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty,
                count: None,
            };
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[
                    entry(
                        0,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                    entry(
                        1,
                        wgpu::BindingType::StorageTexture {
                            access: wgpu::StorageTextureAccess::WriteOnly,
                            format: wgpu::TextureFormat::Rgba16Float,
                            view_dimension: wgpu::TextureViewDimension::D2,
                        },
                    ),
                ],
            });
            let module = device.create_shader_module(wgpu::include_wgsl!(
                "../../literaw-gpu/shaders/pyramid/downsample2x.wgsl"
            ));
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: Some(&pl),
                module: &module,
                entry_point: Some("downsample2x"),
                compilation_options: Default::default(),
                cache: None,
            });
            Some(Self {
                device,
                queue,
                layout,
                pipeline,
            })
        }

        fn texture(
            &self,
            (width, height): (u32, u32),
            format: wgpu::TextureFormat,
            usage: wgpu::TextureUsages,
        ) -> wgpu::Texture {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        }

        pub fn downsample(&self, src: &LinearImage) -> LinearImage {
            use wgpu::TextureUsages as U;
            let (w, h) = (src.w.div_ceil(2), src.h.div_ceil(2));
            let input = self.texture(
                (src.w, src.h),
                wgpu::TextureFormat::Rgba32Float,
                U::TEXTURE_BINDING | U::COPY_DST,
            );
            self.queue.write_texture(
                input.as_image_copy(),
                bytemuck::cast_slice(&src.data),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(src.w * 16),
                    rows_per_image: None,
                },
                input.size(),
            );
            let output = self.texture(
                (w, h),
                wgpu::TextureFormat::Rgba16Float,
                U::STORAGE_BINDING | U::COPY_SRC,
            );
            let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
            let (in_view, out_view) = (view(&input), view(&output));
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&in_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&out_view),
                    },
                ],
            });
            let stride = (w * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(stride * h),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc = self.device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &bind, &[]);
                pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
            }
            enc.copy_texture_to_buffer(
                output.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(stride),
                        rows_per_image: None,
                    },
                },
                output.size(),
            );
            self.queue.submit([enc.finish()]);
            readback.slice(..).map_async(wgpu::MapMode::Read, |r| {
                r.expect("map readback");
            });
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("poll");
            let bytes = readback.slice(..).get_mapped_range().expect("range");
            let data = bytes
                .chunks(stride as usize)
                .flat_map(|row| row[..w as usize * 8].chunks(8))
                .map(|px| std::array::from_fn(|c| f16_to_f32([px[2 * c], px[2 * c + 1]])))
                .collect();
            LinearImage { w, h, data }
        }
    }

    /// Giải mã IEEE binary16 hữu hạn.
    fn f16_to_f32(le: [u8; 2]) -> f32 {
        let v = u16::from_le_bytes(le);
        let (exp, frac) = (i32::from((v >> 10) & 31), f32::from(v & 1023));
        let mag = if exp == 0 {
            frac * 2f32.powi(-24)
        } else {
            (1024.0 + frac) * 2f32.powi(exp - 25)
        };
        if v & 0x8000 == 0 { mag } else { -mag }
    }
}
