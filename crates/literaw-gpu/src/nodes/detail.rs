//! N04N à trous trên GPU (SPEC-P09 plan §2.9): mỗi thang 1 pass ngang + 1 pass dọc (dilation,
//! shared memory tile 16×16 có halo), rồi 1 pass co + tái tạo. Tham chiếu CPU:
//! `literaw_core::nodes::denoise::DenoiseResolved::apply_cpu`.

use wgpu::util::DeviceExt;

const WGSL: &str = concat!(
    include_str!("../../shaders/detail/uniforms.wgsl"),
    include_str!("../../shaders/detail/denoise_atrous.wgsl"),
);
const WG: u32 = 16;
/// Số thang à trous tại L0 (`DenoiseConsts::SCALES`).
const SCALES: u32 = 4;
/// `size_of::<DenoiseParamsGpu>()` (contract `detail_uniforms.wgsl`).
const PARAMS_SIZE: usize = 112;

#[derive(Debug, thiserror::Error)]
pub enum DetailGpuError {
    #[error("ảnh {len} px không khớp {width}×{height}")]
    BadSize { len: usize, width: u32, height: u32 },
    #[error("uniform {0} B, cần {PARAMS_SIZE} B (DenoiseParamsGpu)")]
    ParamsSize(usize),
    #[error("đọc kết quả GPU thất bại: {0}")]
    Readback(#[from] wgpu::BufferAsyncError),
    #[error("chờ GPU thất bại: {0}")]
    Poll(#[from] wgpu::PollError),
    #[error("ánh xạ buffer đọc thất bại: {0}")]
    MapRange(#[from] wgpu::MapRangeError),
}

/// Pipeline N04N đã biên dịch cho một `wgpu::Device`.
pub struct AtrousDenoise {
    layout: wgpu::BindGroupLayout,
    h_pass: wgpu::ComputePipeline,
    v_pass: wgpu::ComputePipeline,
    rec_pass: wgpu::ComputePipeline,
    f16_details: bool,
}

impl AtrousDenoise {
    /// `f16_details`: lưu `w_j` f16 (mặc định plan §2.9); `false` ⇒ f32.
    #[must_use]
    pub fn new(device: &wgpu::Device, f16_details: bool) -> Self {
        let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let storage = |read_only| wgpu::BufferBindingType::Storage { read_only };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("denoise_atrous"),
            entries: &[
                buffer(0, wgpu::BufferBindingType::Uniform),
                buffer(1, storage(true)),
                buffer(2, storage(true)),
                buffer(3, storage(false)),
                buffer(4, storage(false)),
                buffer(5, wgpu::BufferBindingType::Uniform),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("denoise_atrous"),
            source: wgpu::ShaderSource::Wgsl(WGSL.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("denoise_atrous"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let constants = [("DETAIL_F16", if f16_details { 1.0 } else { 0.0 })];
        let pipeline = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &constants,
                    ..Default::default()
                },
                cache: None,
            })
        };
        Self {
            h_pass: pipeline("h_pass"),
            v_pass: pipeline("v_pass"),
            rec_pass: pipeline("rec_pass"),
            layout,
            f16_details,
        }
    }

    /// Khử nhiễu ảnh camera RGB mức `level` tại chỗ.
    ///
    /// `params(scale, dilation)` trả `DenoiseParamsGpu` (literaw-core) cho từng pass: thang
    /// `1..=max(J, 2)` với dilation `2^(scale−1)`, rồi pass co với `(J, 0)` — `J = max(1, 4 − L)`.
    ///
    /// # Errors
    /// Kích thước ảnh/uniform sai, hoặc GPU không trả kết quả.
    #[allow(clippy::too_many_lines)] // chuỗi pass tuyến tính, tách ra không dễ đọc hơn
    pub fn run<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        img: &mut [[f32; 3]],
        (width, height): (u32, u32),
        level: u32,
        params: impl Fn(u32, u32) -> P,
    ) -> Result<(), DetailGpuError> {
        use wgpu::BufferUsages as U;
        let n = img.len();
        if (width as usize).checked_mul(height as usize) != Some(n) {
            return Err(DetailGpuError::BadSize {
                len: n,
                width,
                height,
            });
        }
        if size_of::<P>() != PARAMS_SIZE {
            return Err(DetailGpuError::ParamsSize(size_of::<P>()));
        }
        if n == 0 {
            return Ok(());
        }
        let scales = SCALES.saturating_sub(level).max(1);
        // Cần ít nhất 2 thang để có c₂ (trung bình cục bộ cho σ(μ)).
        let decomp = scales.max(2);
        let px = n as u64;
        // shortcut: cả ảnh trong 1 storage buffer (giới hạn binding ~128 MiB ≈ 8 MP);
        // ảnh lớn đi theo tile có halo ở executor (T-P09-08).
        let init = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let plane = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: px * 16,
                usage: U::STORAGE | usage,
                mapped_at_creation: false,
            })
        };
        let rgba: Vec<[f32; 4]> = img.iter().map(|&[r, g, b]| [r, g, b, 0.0]).collect();
        let src = init(bytemuck::cast_slice(&rgba), U::STORAGE);
        let size = init(bytemuck::cast_slice(&[width, height, 0, 0]), U::UNIFORM);
        let (tmp, ca, cb, c2) = (
            plane(U::empty()),
            plane(U::empty()),
            plane(U::empty()),
            plane(U::empty()),
        );
        let out = plane(U::COPY_SRC);
        let words = if self.f16_details { 2 } else { 3 };
        let details = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: px * u64::from(decomp) * words * 4,
            usage: U::STORAGE,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: px * 16,
            usage: U::COPY_DST | U::MAP_READ,
            mapped_at_creation: false,
        });
        let bind =
            |uniform: &wgpu::Buffer, b1: &wgpu::Buffer, b2: &wgpu::Buffer, b3: &wgpu::Buffer| {
                let entries: Vec<_> = [uniform, b1, b2, b3, &details, &size]
                    .into_iter()
                    .zip(0..)
                    .map(|(buf, binding)| wgpu::BindGroupEntry {
                        binding,
                        resource: buf.as_entire_binding(),
                    })
                    .collect();
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.layout,
                    entries: &entries,
                })
            };
        let groups = (width.div_ceil(WG), height.div_ceil(WG));
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            let mut run = |pipeline: &wgpu::ComputePipeline, group: &wgpu::BindGroup| {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                pass.dispatch_workgroups(groups.0, groups.1, 1);
            };
            let mut prev = &src;
            for j in 1..=decomp {
                let uniform = init(bytemuck::bytes_of(&params(j, 1 << (j - 1))), U::UNIFORM);
                // c₂ giữ riêng cho pass co; c_1, c_3, c_4 luân phiên ca/cb.
                let next = match j {
                    2 => &c2,
                    _ if std::ptr::eq(prev, &raw const ca) => &cb,
                    _ => &ca,
                };
                run(&self.h_pass, &bind(&uniform, prev, prev, &tmp));
                run(&self.v_pass, &bind(&uniform, prev, &tmp, next));
                prev = next;
            }
            let uniform = init(bytemuck::bytes_of(&params(scales, 0)), U::UNIFORM);
            run(&self.rec_pass, &bind(&uniform, &src, &c2, &out));
        }
        enc.copy_buffer_to_buffer(&out, 0, &readback, 0, px * 16);
        queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv().map_err(|_| wgpu::BufferAsyncError)??;
        {
            let bytes = readback.slice(..).get_mapped_range()?;
            let data: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
            for (x, &[r, g, b, _]) in img.iter_mut().zip(data) {
                *x = [r, g, b];
            }
        }
        readback.unmap();
        Ok(())
    }
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::many_single_char_names
)]
mod tests {
    use super::*;
    use literaw_core::nodes::denoise::{
        DENOISE_IMPL, DenoiseConsts, DenoiseParamsGpu, DenoiseResolved, NoiseModel,
    };
    use literaw_core::params::Denoise;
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

    fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        eprintln!("adapter: {:?}", adapter.get_info());
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
    }

    /// Uniform theo contract cho một pass (việc của executor T-P09-08; ở đây cho test).
    fn uniform(r: &DenoiseResolved, scale: u32, dilation: u32) -> DenoiseParamsGpu {
        let l = r.level as usize;
        let shift = |t: [f32; 4]| std::array::from_fn(|j| t.get(j + l).copied().unwrap_or(0.0));
        let pad = |[x, y, z]: [f32; 3]| [x, y, z, 0.0];
        DenoiseParamsGpu {
            a: pad(r.model.a),
            b: pad(r.model.b),
            wb: pad(r.model.wb),
            g_luma: shift(DenoiseConsts::G_LUMA),
            h_chroma: shift(DenoiseConsts::H_CHROMA),
            k_y: r.k_y,
            k_c: r.k_c,
            retain: r.retain,
            level_noise: DenoiseConsts::LEVEL_NOISE_FACTOR.powi(r.level as i32),
            scale,
            dilation,
            _pad: [0; 2],
        }
    }

    /// splitmix64 → [0, 1), tất định.
    fn uniform01(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Gradient + texture + nhiễu Poisson–Gauss xấp xỉ theo `model`; 1 pixel NaN (REQ-P09-15).
    fn noisy(w: usize, h: usize, model: &NoiseModel) -> Vec<[f32; 3]> {
        let mut seed = 11;
        let mut img: Vec<[f32; 3]> = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f64, (i / w) as f64);
                std::array::from_fn(|c| {
                    let clean = 0.1
                        + 0.6 * x / w as f64
                        + 0.15 * (0.3 * x + 0.2 * y + c as f64).sin()
                        + 0.1 * y / h as f64;
                    let var = f64::from(model.a[c]) * clean + f64::from(model.b[c]);
                    // Box–Muller
                    let r = (-2.0 * (1.0 - uniform01(&mut seed)).ln()).sqrt();
                    let n = r * (std::f64::consts::TAU * uniform01(&mut seed)).cos();
                    (clean + var.sqrt() * n) as f32
                })
            })
            .collect();
        img[w + 3] = [f32::NAN, f32::INFINITY, 0.5];
        img
    }

    /// SSIM trung bình (cửa sổ 8×8, bước 4, dải động 1) của một kênh.
    fn ssim(a: &[[f32; 3]], b: &[[f32; 3]], w: usize, h: usize, c: usize) -> f64 {
        const C1: f64 = 0.01 * 0.01;
        const C2: f64 = 0.03 * 0.03;
        let (mut sum, mut count) = (0.0, 0.0);
        for y0 in (0..=h - 8).step_by(4) {
            for x0 in (0..=w - 8).step_by(4) {
                let px =
                    |img: &[[f32; 3]], i: usize| f64::from(img[(y0 + i / 8) * w + x0 + i % 8][c]);
                let mean = |img| (0..64).map(|i| px(img, i)).sum::<f64>() / 64.0;
                let (ma, mb) = (mean(a), mean(b));
                let (mut va, mut vb, mut cov) = (0.0, 0.0, 0.0);
                for i in 0..64 {
                    let (da, db) = (px(a, i) - ma, px(b, i) - mb);
                    va += da * da;
                    vb += db * db;
                    cov += da * db;
                }
                let (va, vb, cov) = (va / 63.0, vb / 63.0, cov / 63.0);
                sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                    / ((ma * ma + mb * mb + C1) * (va + vb + C2));
                count += 1.0;
            }
        }
        sum / count
    }

    fn model() -> NoiseModel {
        NoiseModel {
            a: [0.002, 0.001, 0.003],
            b: [1e-4, 1e-4, 2e-4],
            wb: [2.0, 1.0, 1.6],
            valid_bins: [32, 32, 32],
            fallback: false,
            impl_version: DENOISE_IMPL.to_string(),
        }
    }

    fn resolved(level: u32) -> DenoiseResolved {
        let p = Denoise {
            luma: 70,
            luma_detail: 40,
            chroma: 60,
            ..Denoise::default()
        };
        DenoiseResolved::from_params(&p, level, model())
    }

    /// (CPU, GPU) cho cùng đầu vào.
    fn both(
        dev: &(wgpu::Device, wgpu::Queue),
        f16: bool,
        r: &DenoiseResolved,
        input: &[[f32; 3]],
        size: (u32, u32),
    ) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let mut cpu = input.to_vec();
        r.apply_cpu(&mut cpu, size.0, size.1);
        let mut gpu = input.to_vec();
        AtrousDenoise::new(&dev.0, f16)
            .run(&dev.0, &dev.1, &mut gpu, size, r.level, |s, d| {
                uniform(r, s, d)
            })
            .expect("gpu run");
        (cpu, gpu)
    }

    fn max_err(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
        a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max)
    }

    // TC-INT-PIPE-005 (phần N04N): GPU vs CPU MT-1, SSIM ≥ 0,995 mỗi kênh, mọi level, f16 và f32.
    #[test]
    fn gpu_matches_cpu_reference() {
        let Some(dev) = gpu() else {
            eprintln!("SKIP gpu_matches_cpu_reference: không có adapter wgpu");
            return;
        };
        let (w, h) = (100, 70); // không chia hết cho 16: kiểm biên workgroup
        let input = noisy(w, h, &model());
        for level in 0..=3 {
            let r = resolved(level);
            for f16 in [true, false] {
                let (cpu, gpu) = both(&dev, f16, &r, &input, (w as u32, h as u32));
                assert!(
                    gpu.iter().flatten().all(|v| v.is_finite()),
                    "L{level} f16={f16}: NaN/Inf"
                );
                let err = max_err(&cpu, &gpu);
                for c in 0..3 {
                    let s = ssim(&cpu, &gpu, w, h, c);
                    eprintln!("L{level} f16={f16} c={c}: SSIM {s:.6}, max |Δ| {err:.2e}");
                    assert!(s >= 0.995, "L{level} f16={f16} c={c}: SSIM {s}");
                }
                if !f16 {
                    assert!(err <= 1e-4, "L{level} f32: max |Δ| {err}");
                }
            }
            // Test không rỗng: khử nhiễu thực sự đổi ảnh.
            let mut cpu = input.clone();
            r.apply_cpu(&mut cpu, w as u32, h as u32);
            let moved = max_err(&cpu, &input);
            assert!(moved > 1e-2, "L{level}: CPU gần như không đổi ({moved})");
        }
    }

    // TC-INT-PIPE-005: ảnh nhỏ hơn dilation (biên mirror lặp) vẫn khớp CPU.
    #[test]
    fn tiny_image_mirror_matches_cpu() {
        let Some(dev) = gpu() else {
            eprintln!("SKIP tiny_image_mirror_matches_cpu: không có adapter wgpu");
            return;
        };
        for (w, h) in [(5, 3), (1, 7)] {
            let input = noisy(w, h, &model());
            let (cpu, gpu) = both(&dev, false, &resolved(0), &input, (w as u32, h as u32));
            let err = max_err(&cpu, &gpu);
            assert!(err <= 1e-4, "{w}×{h}: max |Δ| {err}");
        }
    }

    #[test]
    fn rejects_bad_sizes() {
        let Some(dev) = gpu() else {
            return;
        };
        let dn = AtrousDenoise::new(&dev.0, true);
        let mut img = vec![[0.0; 3]; 6];
        let r = resolved(0);
        let bad = dn.run(&dev.0, &dev.1, &mut img, (4, 2), 0, |s, d| {
            uniform(&r, s, d)
        });
        assert!(matches!(bad, Err(DetailGpuError::BadSize { .. })));
        let bad = dn.run(&dev.0, &dev.1, &mut img, (3, 2), 0, |_, _| [0_u32; 4]);
        assert!(matches!(bad, Err(DetailGpuError::ParamsSize(16))));
    }
}
