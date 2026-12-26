//! N01 trên GPU (SPEC-P03 plan §3.1, §4): upload mosaic `R16Uint` + `n01_normalize.wgsl` →
//! tile `r32float`. Tham chiếu CPU: `literaw_core::nodes::demosaic::normalize::normalize_tile_cpu`.
//! N04 RCD (plan §3.2): `rcd.wgsl` → tile `rgba32float`.
//! N04 HQ-Bayer (plan §3.3, §3.5): `hq_menon.wgsl` + `falsecolor.wgsl` → tile `rgba32float`.
//! N04 Markesteijn-1 (plan §3.4–3.5): `markesteijn.wgsl` + `falsecolor.wgsl` → tile `rgba32float`.

/// Cùng phiên bản wgpu với các kiểu GPU trong API này.
pub use wgpu;

const N01_WGSL: &str = concat!(
    include_str!("../../shaders/demosaic/common.wgsl"),
    include_str!("../../shaders/demosaic/n01_normalize.wgsl"),
);
const RCD_WGSL: &str = concat!(
    include_str!("../../shaders/demosaic/common.wgsl"),
    include_str!("../../shaders/demosaic/rcd.wgsl"),
);
const HQ_WGSL: &str = concat!(
    include_str!("../../shaders/demosaic/common.wgsl"),
    include_str!("../../shaders/demosaic/hq_menon.wgsl"),
);
const MK_WGSL: &str = concat!(
    include_str!("../../shaders/demosaic/common.wgsl"),
    include_str!("../../shaders/demosaic/markesteijn.wgsl"),
);
const FALSECOLOR_WGSL: &str = concat!(
    include_str!("../../shaders/demosaic/common.wgsl"),
    include_str!("../../shaders/demosaic/falsecolor.wgsl"),
);
const FINALIZE_WGSL: &str = concat!(
    include_str!("../../shaders/demosaic/common.wgsl"),
    include_str!("../../shaders/demosaic/finalize.wgsl"),
);
const WG: u32 = 16;
/// Cỡ tile nhỏ nhất trước khi chịu thua (REQ-P03-15).
const MIN_TILE: u32 = 256;

/// Thử `attempt` với tile `start`, rồi giảm nửa tới 256 px mỗi khi nó trả `None` (hết VRAM).
/// `None` ở cỡ cuối: người gọi trả `ExecError::Oom` để scheduler chuyển sang CPU.
pub fn tile_ladder<T>(start: u32, mut attempt: impl FnMut(u32) -> Option<T>) -> Option<T> {
    std::iter::successors(Some(start), |&t| {
        (t > MIN_TILE).then_some((t / 2).max(MIN_TILE))
    })
    .find_map(&mut attempt)
}
/// `size_of::<DemosaicParams>()` (contract `demosaic_uniforms.wgsl`).
const PARAMS_SIZE: usize = 496;
/// `size_of::<AlgoParams>()`.
const ALGO_SIZE: usize = 32;
/// `XtransTables.taps`: 36 pha × 8 hướng × 6 tap × 16 B.
const TAPS_SIZE: usize = 36 * 8 * 6 * 16;
const M1_DIRS: u32 = 4;
const M3_DIRS: u32 = 8;
/// Số hướng mỗi lô ở bước green M3, để giảm VRAM tạm/tile 512² (ngân sách spec §5).
const M3_BATCH: u32 = 2;

#[derive(Debug, thiserror::Error)]
pub enum DemosaicGpuError {
    #[error("mosaic {len} px không khớp {width}×{height}")]
    BadSize { len: usize, width: u32, height: u32 },
    #[error("kích thước {width}×{height} bằng 0 hoặc vượt giới hạn texture {max} px")]
    Dimension { width: u32, height: u32, max: u32 },
    #[error("uniform DemosaicParams không hợp lệ (cỡ, chu kỳ CFA hoặc kích thước ảnh)")]
    Params,
    #[error("bảng XtransTables sai cỡ")]
    Tables,
}

fn check_dims(device: &wgpu::Device, width: u32, height: u32) -> Result<(), DemosaicGpuError> {
    let max = device.limits().max_texture_dimension_2d;
    if width == 0 || height == 0 || width > max || height > max {
        return Err(DemosaicGpuError::Dimension { width, height, max });
    }
    Ok(())
}

fn texture(
    device: &wgpu::Device,
    (width, height, depth_or_array_layers): (u32, u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("demosaic"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers,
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

/// Pipeline N01 đã biên dịch cho một `wgpu::Device`.
pub struct Normalize {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl Normalize {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("n01"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    3,
                    wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::R32Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                ),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("n01"),
            source: wgpu::ShaderSource::Wgsl(N01_WGSL.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("n01"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("n01"),
            layout: Some(&pl),
            module: &module,
            entry_point: Some("normalize"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { layout, pipeline }
    }

    /// Upload mosaic (stride = width) thành texture `R16Uint`; một lần cho mỗi ảnh.
    ///
    /// # Errors
    /// Kích thước 0 / vượt giới hạn texture, hoặc độ dài mosaic không khớp.
    pub fn upload(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mosaic: &[u16],
        (width, height): (u32, u32),
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        check_dims(device, width, height)?;
        if (width as usize).checked_mul(height as usize) != Some(mosaic.len()) {
            return Err(DemosaicGpuError::BadSize {
                len: mosaic.len(),
                width,
                height,
            });
        }
        let tex = texture(
            device,
            (width, height, 1),
            wgpu::TextureFormat::R16Uint,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        queue.write_texture(
            tex.as_image_copy(),
            bytemuck::cast_slice(mosaic),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 2),
                rows_per_image: None,
            },
            tex.size(),
        );
        Ok(tex)
    }

    /// Ghi pass N01 cho một tile vào `enc`; trả texture `r32float` cỡ `tile_size`.
    ///
    /// `params` là `DemosaicParams` (literaw-core; crate này không phụ thuộc core được).
    ///
    /// # Errors
    /// Uniform sai cỡ / chu kỳ CFA / `image_size` khác mosaic, hoặc tile vượt giới hạn texture.
    pub fn encode<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        mosaic: &wgpu::Texture,
        params: &P,
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        use wgpu::util::DeviceExt;
        let bytes = bytemuck::bytes_of(params);
        if bytes.len() != PARAMS_SIZE {
            return Err(DemosaicGpuError::Params);
        }
        // Offset trong uniform: tile_size 8, image_size 16, cfa_period 40.
        let word = |offset: usize| bytemuck::pod_read_unaligned::<u32>(&bytes[offset..offset + 4]);
        let (tile_w, tile_h) = (word(8), word(12));
        if (word(16), word(20)) != (mosaic.width(), mosaic.height()) || !matches!(word(40), 2 | 6) {
            return Err(DemosaicGpuError::Params);
        }
        check_dims(device, tile_w, tile_h)?;
        let out = texture(
            device,
            (tile_w, tile_h, 1),
            wgpu::TextureFormat::R32Float,
            wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("n01 uniform"),
            contents: bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (src, dst) = (view(mosaic), view(&out));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("n01"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&src),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&dst),
                },
            ],
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(tile_w.div_ceil(WG), tile_h.div_ceil(WG), 1);
        drop(pass);
        Ok(out)
    }
}

fn shader(device: &wgpu::Device, label: &str, source: &'static str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

/// Pipeline compute với bind group layout suy ra từ shader.
fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    entry: &str,
) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn uniform(device: &wgpu::Device, contents: &[u8]) -> wgpu::Buffer {
    use wgpu::util::DeviceExt;
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("demosaic uniform"),
        contents,
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

/// Ghi một dispatch phủ `w × h` px với workgroup `wg × wg`.
fn dispatch(
    device: &wgpu::Device,
    pass: &mut wgpu::ComputePass<'_>,
    pipeline: &wgpu::ComputePipeline,
    (w, h, wg): (u32, u32, u32),
    bindings: &[&(u32, wgpu::BindingResource<'_>)],
) {
    let entries: Vec<_> = bindings
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("demosaic"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(w.div_ceil(wg), h.div_ceil(wg), 1);
}

/// Kiểm uniform của kernel Bayer; trả cỡ tile (= cỡ `mosaic`).
fn check_bayer(
    params: &[u8],
    algo: &[u8],
    mosaic: &wgpu::Texture,
) -> Result<(u32, u32), DemosaicGpuError> {
    if params.len() != PARAMS_SIZE || algo.len() != ALGO_SIZE {
        return Err(DemosaicGpuError::Params);
    }
    // Offset trong uniform: tile_size 8, cfa_period 40, cfa 336.
    let word = |offset: usize| bytemuck::pod_read_unaligned::<u32>(&params[offset..offset + 4]);
    let (w, h) = (mosaic.width(), mosaic.height());
    let cfa = [336, 340, 344, 348].map(word);
    if (word(8), word(12)) != (w, h)
        || word(40) != 2
        || !matches!(
            cfa,
            [0, 1, 1, 2] | [2, 1, 1, 0] | [1, 0, 2, 1] | [1, 2, 0, 1]
        )
    {
        return Err(DemosaicGpuError::Params);
    }
    Ok((w, h))
}

/// Pipeline RCD (Bayer) đã biên dịch cho một `wgpu::Device`.
///
/// Mọi pass chỉ ghi storage texture write-only nên không cần feature tuỳ chọn nào của adapter.
pub struct Rcd {
    vh: wgpu::ComputePipeline,
    lpf: wgpu::ComputePipeline,
    green: wgpu::ComputePipeline,
    pq: wgpu::ComputePipeline,
    rb_at_rb: wgpu::ComputePipeline,
    rb_at_g: wgpu::ComputePipeline,
}

impl Rcd {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let module = shader(device, "rcd", RCD_WGSL);
        let pipeline = |entry| pipeline(device, &module, entry);
        Self {
            vh: pipeline("rcd_vh"),
            lpf: pipeline("rcd_lpf"),
            green: pipeline("rcd_green"),
            pq: pipeline("rcd_pq"),
            rb_at_rb: pipeline("rcd_rb_at_rb"),
            rb_at_g: pipeline("rcd_rb_at_g"),
        }
    }

    /// Ghi 6 pass RCD cho một tile N01 (`r32float`, gồm halo) vào `enc`; trả texture `rgba32float`
    /// cùng cỡ tile, cùng miền `×wb_ref`. Chỉ vùng lõi (bỏ halo) là hợp lệ.
    ///
    /// `params`/`algo` là `DemosaicParams`/`AlgoParams` (literaw-core).
    ///
    /// # Errors
    /// `Params` nếu uniform sai cỡ, CFA không phải Bayer RGB hợp lệ hoặc cỡ tile khác `mosaic`.
    pub fn encode<P: bytemuck::Pod, A: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        mosaic: &wgpu::Texture,
        params: &P,
        algo: &A,
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        use wgpu::TextureFormat as F;
        let (params, algo) = (bytemuck::bytes_of(params), bytemuck::bytes_of(algo));
        let (w, h) = check_bayer(params, algo, mosaic)?;
        let (u, a) = (uniform(device, params), uniform(device, algo));
        let usage = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING;
        let tmp = || texture(device, (w, h, 1), F::R32Float, usage);
        // `low` hết dùng sau `rcd_green` nên `rcd_pq` ghi đè lên nó: tạm 4 × r32float (kể cả `mosaic`
        // là 20 B/px, plan §4.1).
        let (vh, low_pq, green, other) = (tmp(), tmp(), tmp(), tmp());
        let out = texture(
            device,
            (w, h, 1),
            F::Rgba32Float,
            usage | wgpu::TextureUsages::COPY_SRC,
        );
        let [mosaic, vh, low_pq, green, other, dst] = [mosaic, &vh, &low_pq, &green, &other, &out]
            .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let tex = wgpu::BindingResource::TextureView;
        let (u, a) = ((0, u.as_entire_binding()), (1, a.as_entire_binding()));
        let (mosaic, vh, low_pq) = ((2, tex(&mosaic)), (3, tex(&vh)), (4, tex(&low_pq)));
        let (green, other, dst) = ((5, tex(&green)), (6, tex(&other)), (7, tex(&dst)));

        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        let mut run =
            |pipeline, bindings: &[_]| dispatch(device, &mut pass, pipeline, (w, h, WG), bindings);
        run(&self.vh, &[&u, &a, &mosaic, &vh]);
        run(&self.lpf, &[&u, &mosaic, &low_pq]);
        run(&self.green, &[&u, &a, &mosaic, &vh, &low_pq, &green]);
        run(&self.pq, &[&u, &a, &mosaic, &low_pq]);
        run(&self.rb_at_rb, &[&u, &a, &mosaic, &low_pq, &green, &other]);
        run(&self.rb_at_g, &[&u, &mosaic, &vh, &green, &other, &dst]);
        drop(pass);
        Ok(out)
    }
}

/// Pipeline HQ-Bayer (Menon 2007) + median chênh màu đã biên dịch cho một `wgpu::Device`.
///
/// VRAM tạm 48 B/px kể cả `mosaic` và ảnh ra; cộng đầu ra `finalize` là 56 B/px: ≈ 62 MB cho tile
/// 1024 + halo 16, ≈ 36 MB cho tile 768. Tier B/C nên bắt đầu [`tile_ladder`] ở 768 (plan §4.1).
///
/// Mọi pass chỉ ghi storage texture write-only nên không cần feature tuỳ chọn nào của adapter.
pub struct Hq {
    green_hv: wgpu::ComputePipeline,
    decide: wgpu::ComputePipeline,
    rb: wgpu::ComputePipeline,
    refine_green: wgpu::ComputePipeline,
    refine: wgpu::ComputePipeline,
    median: wgpu::ComputePipeline,
    clamp: wgpu::ComputePipeline,
}

impl Hq {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let hq = shader(device, "hq", HQ_WGSL);
        let falsecolor = shader(device, "falsecolor", FALSECOLOR_WGSL);
        Self {
            green_hv: pipeline(device, &hq, "hq_green_hv"),
            decide: pipeline(device, &hq, "hq_decide"),
            rb: pipeline(device, &hq, "hq_rb"),
            refine_green: pipeline(device, &hq, "hq_refine_green"),
            refine: pipeline(device, &hq, "hq_refine"),
            median: pipeline(device, &falsecolor, "median_chroma"),
            clamp: pipeline(device, &hq, "hq_clamp"),
        }
    }

    /// Ghi các pass HQ cho một tile N01 (`r32float`, gồm halo) vào `enc`; trả texture `rgba32float`
    /// cùng cỡ tile, cùng miền `×wb_ref`, ≥ 0. Chỉ vùng lõi (bỏ halo) là hợp lệ.
    ///
    /// `params`/`algo` là `DemosaicParams`/`AlgoParams` (literaw-core).
    ///
    /// # Errors
    /// `Params` nếu uniform sai cỡ, CFA không phải Bayer RGB hợp lệ hoặc cỡ tile khác `mosaic`.
    pub fn encode<P: bytemuck::Pod, A: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        mosaic: &wgpu::Texture,
        params: &P,
        algo: &A,
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        use wgpu::TextureFormat as F;
        let (params, algo) = (bytemuck::bytes_of(params), bytemuck::bytes_of(algo));
        let (w, h) = check_bayer(params, algo, mosaic)?;
        let (u, a) = (uniform(device, params), uniform(device, algo));
        let usage = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING;
        let tmp = |format| texture(device, (w, h, 1), format, usage);
        // `hq_refine_green` ghi đè lên green H/V; hai ảnh RGB luân phiên làm đầu vào và đầu ra.
        let (green, horiz, rgb) = (tmp(F::Rg32Float), tmp(F::R32Float), tmp(F::Rgba32Float));
        let out = texture(
            device,
            (w, h, 1),
            F::Rgba32Float,
            usage | wgpu::TextureUsages::COPY_SRC,
        );
        let [mosaic, green, horiz, rgb, dst] = [mosaic, &green, &horiz, &rgb, &out]
            .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let tex = wgpu::BindingResource::TextureView;
        let (u, a) = ((0, u.as_entire_binding()), (1, a.as_entire_binding()));
        let (mosaic, green, horiz) = ((2, tex(&mosaic)), (3, tex(&green)), (4, tex(&horiz)));

        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        let mut run = |pipeline, wg, bindings: &[&(u32, wgpu::BindingResource<'_>)]| {
            dispatch(device, &mut pass, pipeline, (w, h, wg), bindings);
        };
        let (rgb_in, dst_out) = ((5, tex(&rgb)), (6, tex(&dst)));
        run(&self.green_hv, WG, &[&u, &mosaic, &green]);
        run(&self.decide, 8, &[&u, &a, &mosaic, &green, &horiz]);
        run(
            &self.rb,
            WG,
            &[&u, &mosaic, &green, &horiz, &(6, tex(&rgb))],
        );
        run(
            &self.refine_green,
            WG,
            &[&u, &mosaic, &green, &horiz, &rgb_in],
        );
        run(&self.refine, WG, &[&u, &mosaic, &green, &horiz, &dst_out]);
        run(&self.median, 8, &[&u, &(2, tex(&dst)), &(3, tex(&rgb))]);
        run(&self.clamp, WG, &[&u, &rgb_in, &dst_out]);
        drop(pass);
        Ok(out)
    }
}

/// Pipeline Markesteijn-1 + median chênh màu đã biên dịch cho một `wgpu::Device`.
///
/// Mọi pass chỉ ghi storage texture write-only nên không cần feature tuỳ chọn nào của adapter.
pub struct Markesteijn {
    green_dirs: wgpu::ComputePipeline,
    rb_dirs: wgpu::ComputePipeline,
    deriv: wgpu::ComputePipeline,
    homog: wgpu::ComputePipeline,
    select: wgpu::ComputePipeline,
    median: wgpu::ComputePipeline,
    /// M3: mỗi lô `M3_BATCH` hướng có một bản pipeline với `dir_base` riêng.
    m3_green_dirs: Vec<wgpu::ComputePipeline>,
    m3_green_refine: Vec<wgpu::ComputePipeline>,
    m3_rb_dirs: Vec<wgpu::ComputePipeline>,
}

impl Markesteijn {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let mk = shader(device, "markesteijn", MK_WGSL);
        let falsecolor = shader(device, "falsecolor", FALSECOLOR_WGSL);
        let batches = |entry: &str| -> Vec<_> {
            (0..M3_DIRS)
                .step_by(M3_BATCH as usize)
                .map(|d0| {
                    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some(entry),
                        layout: None,
                        module: &mk,
                        entry_point: Some(entry),
                        compilation_options: wgpu::PipelineCompilationOptions {
                            constants: &[("dir_base", f64::from(d0))],
                            ..Default::default()
                        },
                        cache: None,
                    })
                })
                .collect()
        };
        Self {
            green_dirs: pipeline(device, &mk, "mk_green_dirs"),
            rb_dirs: pipeline(device, &mk, "mk_rb_dirs"),
            deriv: pipeline(device, &mk, "mk_deriv"),
            homog: pipeline(device, &mk, "mk_homog"),
            select: pipeline(device, &mk, "mk_select"),
            median: pipeline(device, &falsecolor, "median_chroma"),
            m3_green_dirs: batches("mk_green_dirs"),
            m3_green_refine: batches("mk_green_refine"),
            m3_rb_dirs: batches("mk_rb_dirs"),
        }
    }

    /// Upload `XtransTables` (một lần cho mỗi ảnh): `header` = `[n_dirs, halfsize_py, halfsize_px, 0]`,
    /// `taps` = `XtransTables::taps` của literaw-core.
    ///
    /// # Errors
    /// `Tables` nếu `taps` không đúng 36 × 8 × 6 phần tử 16 byte.
    pub fn upload_tables<T: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        header: [u32; 4],
        taps: &[T],
    ) -> Result<wgpu::Buffer, DemosaicGpuError> {
        use wgpu::util::DeviceExt;
        let taps: &[u8] = bytemuck::cast_slice(taps);
        if taps.len() != TAPS_SIZE {
            return Err(DemosaicGpuError::Tables);
        }
        Ok(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("xtrans tables"),
                contents: &[bytemuck::bytes_of(&header), taps].concat(),
                usage: wgpu::BufferUsages::STORAGE,
            }),
        )
    }

    /// Ghi các pass M1 cho một tile N01 (`r32float`, gồm halo) vào `enc`; trả texture
    /// `rgba32float` cùng cỡ tile, cùng miền `×wb_ref`. Chỉ vùng lõi (bỏ halo) là hợp lệ.
    ///
    /// `params`/`algo` là `DemosaicParams`/`AlgoParams` (literaw-core).
    ///
    /// # Errors
    /// `Params` nếu uniform sai cỡ, CFA không phải X-Trans, cỡ tile khác `mosaic` hoặc `n_dirs != 4`.
    pub fn encode_m1<P: bytemuck::Pod, A: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        mosaic: &wgpu::Texture,
        params: &P,
        algo: &A,
        tables: &wgpu::Buffer,
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        use wgpu::TextureFormat as F;
        let (params, algo) = (bytemuck::bytes_of(params), bytemuck::bytes_of(algo));
        if params.len() != PARAMS_SIZE || algo.len() != ALGO_SIZE {
            return Err(DemosaicGpuError::Params);
        }
        // Offset trong uniform: tile_size 8, cfa_period 40; n_dirs 24 (AlgoParams).
        let word =
            |b: &[u8], offset: usize| bytemuck::pod_read_unaligned::<u32>(&b[offset..offset + 4]);
        let (w, h) = (mosaic.width(), mosaic.height());
        if (word(params, 8), word(params, 12)) != (w, h)
            || word(params, 40) != 6
            || word(algo, 24) != M1_DIRS
        {
            return Err(DemosaicGpuError::Params);
        }
        let (u, a) = (uniform(device, params), uniform(device, algo));
        let usage = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING;
        let tmp = |format, layers| texture(device, (w, h, layers), format, usage);
        let green = tmp(F::R32Float, M1_DIRS);
        let dirs = tmp(F::Rgba16Float, M1_DIRS);
        let (flags, homog) = (tmp(F::R32Uint, 1), tmp(F::R32Uint, 1));
        let rgb = tmp(F::Rgba32Float, 1);
        let out = texture(
            device,
            (w, h, 1),
            F::Rgba32Float,
            usage | wgpu::TextureUsages::COPY_SRC,
        );
        let [mosaic, green, dirs, flags, homog, rgb, dst] =
            [mosaic, &green, &dirs, &flags, &homog, &rgb, &out]
                .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let tex = wgpu::BindingResource::TextureView;
        let (u, a) = ((0, u.as_entire_binding()), (1, a.as_entire_binding()));
        let taps = (3, tables.as_entire_binding());

        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        let mut run = |pipeline, wg, bindings: &[&(u32, wgpu::BindingResource<'_>)]| {
            dispatch(device, &mut pass, pipeline, (w, h, wg), bindings);
        };
        let (mosaic, green, dirs) = ((2, tex(&mosaic)), (4, tex(&green)), (5, tex(&dirs)));
        let (flags, homog) = ((6, tex(&flags)), (7, tex(&homog)));
        run(&self.green_dirs, WG, &[&u, &a, &mosaic, &taps, &green]);
        run(&self.rb_dirs, WG, &[&u, &a, &mosaic, &green, &dirs]);
        run(&self.deriv, WG, &[&u, &a, &dirs, &flags]);
        run(&self.homog, WG, &[&u, &flags, &homog]);
        run(&self.select, WG, &[&u, &a, &dirs, &homog, &(8, tex(&rgb))]);
        run(&self.median, 8, &[&u, &(2, tex(&rgb)), &(3, tex(&dst))]);
        drop(pass);
        Ok(out)
    }

    /// Ghi các pass M3 cho một tile N01 (`r32float`, gồm halo) vào `enc`; trả `rgba32float` cùng cỡ
    /// tile. Bước green/RB chạy theo lô `M3_BATCH` hướng (kết quả bit-identical với một lô).
    /// Chỉ vùng lõi (bỏ halo) là hợp lệ.
    ///
    /// # Errors
    /// `Params` nếu uniform sai cỡ, CFA không phải X-Trans, cỡ tile khác `mosaic` hoặc `n_dirs != 8`.
    pub fn encode_m3<P: bytemuck::Pod, A: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        mosaic: &wgpu::Texture,
        params: &P,
        algo: &A,
        tables: &wgpu::Buffer,
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        use wgpu::TextureFormat as F;
        let (params, algo) = (bytemuck::bytes_of(params), bytemuck::bytes_of(algo));
        if params.len() != PARAMS_SIZE || algo.len() != ALGO_SIZE {
            return Err(DemosaicGpuError::Params);
        }
        // Offset trong uniform: tile_size 8, cfa_period 40; n_dirs 24 (AlgoParams).
        let word =
            |b: &[u8], offset: usize| bytemuck::pod_read_unaligned::<u32>(&b[offset..offset + 4]);
        let (w, h) = (mosaic.width(), mosaic.height());
        if (word(params, 8), word(params, 12)) != (w, h)
            || word(params, 40) != 6
            || word(algo, 24) != M3_DIRS
        {
            return Err(DemosaicGpuError::Params);
        }
        let (u, a) = (uniform(device, params), uniform(device, algo));
        let usage = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING;
        let tmp = |format, layers| texture(device, (w, h, layers), format, usage);
        let green = [(); 3].map(|()| tmp(F::R32Float, M3_BATCH));
        let dirs = tmp(F::Rgba16Float, M3_DIRS);
        let (flags, homog) = (tmp(F::R32Uint, 1), tmp(F::R32Uint, 1));
        let rgb = tmp(F::Rgba32Float, 1);
        let out = texture(
            device,
            (w, h, 1),
            F::Rgba32Float,
            usage | wgpu::TextureUsages::COPY_SRC,
        );
        let [
            m_v,
            g1_v,
            g2_v,
            g3_v,
            dirs_v,
            flags_v,
            homog_v,
            rgb_v,
            dst_v,
        ] = [
            mosaic, &green[0], &green[1], &green[2], &dirs, &flags, &homog, &rgb, &out,
        ]
        .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let tex = wgpu::BindingResource::TextureView;
        let (u, a) = ((0, u.as_entire_binding()), (1, a.as_entire_binding()));
        let taps = (3, tables.as_entire_binding());
        let mosaic = (2, tex(&m_v));
        let (dirs, flags, homog) = ((5, tex(&dirs_v)), (6, tex(&flags_v)), (7, tex(&homog_v)));
        // Binding 4 là `green` (đọc/ghi tuỳ pass); 9 là `green_next` (ghi) của lượt refine.
        let (g1, g2, g3) = ((4, tex(&g1_v)), (4, tex(&g2_v)), (4, tex(&g3_v)));
        let (g2_next, g3_next) = ((9, tex(&g2_v)), (9, tex(&g3_v)));

        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        let mut run = |pipeline, wg, bindings: &[&(u32, wgpu::BindingResource<'_>)]| {
            dispatch(device, &mut pass, pipeline, (w, h, wg), bindings);
        };
        for ((first, refine), rb) in self
            .m3_green_dirs
            .iter()
            .zip(&self.m3_green_refine)
            .zip(&self.m3_rb_dirs)
        {
            run(first, WG, &[&u, &a, &taps, &mosaic, &g1]);
            run(refine, WG, &[&u, &a, &taps, &mosaic, &g1, &g2_next]);
            run(refine, WG, &[&u, &a, &taps, &mosaic, &g2, &g3_next]);
            run(rb, WG, &[&u, &a, &mosaic, &g3, &dirs]);
        }
        run(&self.deriv, WG, &[&u, &a, &dirs, &flags]);
        run(&self.homog, WG, &[&u, &flags, &homog]);
        run(
            &self.select,
            WG,
            &[&u, &a, &dirs, &homog, &(8, tex(&rgb_v))],
        );
        run(&self.median, 8, &[&u, &(2, tex(&rgb_v)), &(3, tex(&dst_v))]);
        drop(pass);
        Ok(out)
    }
}

/// Pipeline finalize của N04: gỡ `wb_ref`, ghi bitmask clip vào alpha.
pub struct Finalize {
    pipeline: wgpu::ComputePipeline,
}

impl Finalize {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let module = shader(device, "finalize", FINALIZE_WGSL);
        Self {
            pipeline: pipeline(device, &module, "finalize"),
        }
    }

    /// Ghi pass finalize cho một tile: `rgb` (`rgba32float`, miền `×wb_ref`) + `mosaic` N01 cùng cỡ
    /// → `rgba16float`. Chỉ vùng lõi là hợp lệ.
    ///
    /// # Errors
    /// `Params` nếu uniform sai cỡ hoặc cỡ `rgb`/`mosaic` khác `tile_size`.
    pub fn encode<P: bytemuck::Pod, A: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        rgb: &wgpu::Texture,
        mosaic: &wgpu::Texture,
        params: &P,
        algo: &A,
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        let (params, algo) = (bytemuck::bytes_of(params), bytemuck::bytes_of(algo));
        if params.len() != PARAMS_SIZE || algo.len() != ALGO_SIZE {
            return Err(DemosaicGpuError::Params);
        }
        // Offset trong uniform: tile_size 8.
        let word = |offset: usize| bytemuck::pod_read_unaligned::<u32>(&params[offset..offset + 4]);
        let (w, h) = (mosaic.width(), mosaic.height());
        if (word(8), word(12)) != (w, h) || (rgb.width(), rgb.height()) != (w, h) {
            return Err(DemosaicGpuError::Params);
        }
        let (u, a) = (uniform(device, params), uniform(device, algo));
        let out = texture(
            device,
            (w, h, 1),
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let [rgb, mosaic, dst] =
            [rgb, mosaic, &out].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let tex = wgpu::BindingResource::TextureView;
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        dispatch(
            device,
            &mut pass,
            &self.pipeline,
            (w, h, WG),
            &[
                &(0, u.as_entire_binding()),
                &(1, a.as_entire_binding()),
                &(2, tex(&rgb)),
                &(3, tex(&mosaic)),
                &(4, tex(&dst)),
            ],
        );
        drop(pass);
        Ok(out)
    }
}

/// Vùng lõi trong tọa độ cảm biến L0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ZoomRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

const ZOOM_TILE: u32 = 512;

/// Chia viewport 100% đã cắt theo biên ảnh. Bên gọi có thể bỏ qua tile đã có trong cache
/// và submit từng tile để hiển thị ngay khi xong.
pub fn zoom_tiles(image: [u32; 2], viewport: ZoomRect) -> impl Iterator<Item = ZoomRect> {
    let x1 = viewport.x.saturating_add(viewport.w).min(image[0]);
    let y1 = viewport.y.saturating_add(viewport.h).min(image[1]);
    (viewport.y..y1)
        .step_by(ZOOM_TILE as usize)
        .flat_map(move |y| {
            (viewport.x..x1)
                .step_by(ZOOM_TILE as usize)
                .map(move |x| ZoomRect {
                    x,
                    y,
                    w: (x1 - x).min(ZOOM_TILE),
                    h: (y1 - y).min(ZOOM_TILE),
                })
        })
}

/// Kernel đã giải quyết theo chất lượng Settled L0 (auto: HQ Bayer hoặc Markesteijn-3).
/// Các biến thể RCD/M1 dành cho lựa chọn tường minh của người dùng.
pub enum ZoomKernel<'a> {
    Rcd(&'a Rcd),
    Hq(&'a Hq),
    Markesteijn1(&'a Markesteijn, &'a wgpu::Buffer),
    Markesteijn3(&'a Markesteijn, &'a wgpu::Buffer),
}

/// Đường N01 → N04 cho một cache miss L0. Tái dùng pipeline và mosaic đã nạp.
pub struct ZoomDemosaic<'a> {
    pub normalize: &'a Normalize,
    pub kernel: ZoomKernel<'a>,
    pub finalize: &'a Finalize,
}

impl ZoomDemosaic<'_> {
    /// Ghi lệnh cho một tile rồi trả texture RGBA16Float chỉ chứa vùng lõi.
    ///
    /// `uniforms` là `DemosaicParams` của ảnh và `AlgoParams` của kernel.
    /// `highlight` cung cấp halo (0…8 px) và bước H, nhận mosaic N01 và RGB đã demosaic.
    /// Khi H tắt, truyền `(0, |_, _, rgb| Ok(rgb))`.
    ///
    /// # Errors
    /// Tile rỗng, vượt ảnh/512 px, halo H quá lớn, uniform không hợp lệ hoặc bước H thất bại.
    pub fn encode_tile<P: bytemuck::Pod, A: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        raw: &wgpu::Texture,
        tile: ZoomRect,
        (params, algo): (&P, &A),
        (highlight_halo, highlight): (
            u32,
            impl FnOnce(
                &mut wgpu::CommandEncoder,
                &wgpu::Texture,
                wgpu::Texture,
            ) -> Result<wgpu::Texture, DemosaicGpuError>,
        ),
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        let ZoomRect { x, y, w, h } = tile;
        if !(1..=ZOOM_TILE).contains(&w)
            || !(1..=ZOOM_TILE).contains(&h)
            || x.saturating_add(w) > raw.width()
            || y.saturating_add(h) > raw.height()
            || highlight_halo > 8
        {
            return Err(DemosaicGpuError::Params);
        }
        let (kernel_id, kernel_halo) = match self.kernel {
            ZoomKernel::Rcd(_) => (2, 8),
            ZoomKernel::Hq(_) => (3, 16),
            ZoomKernel::Markesteijn1(..) => (4, 12),
            ZoomKernel::Markesteijn3(..) => (5, 24),
        };
        let halo = kernel_halo + highlight_halo;

        // DemosaicParams: cập nhật header của tile; bảng CFA vẫn theo gốc ảnh.
        let mut params = bytemuck::try_pod_read_unaligned::<[[u32; 4]; PARAMS_SIZE / 16]>(
            bytemuck::bytes_of(params),
        )
        .map_err(|_| DemosaicGpuError::Params)?;
        params[0] = [
            (x.cast_signed() - halo.cast_signed()).cast_unsigned(),
            (y.cast_signed() - halo.cast_signed()).cast_unsigned(),
            w + 2 * halo,
            h + 2 * halo,
        ];
        params[1] = [raw.width(), raw.height(), halo, halo];
        params[2][..2].copy_from_slice(&[w, h]);
        params[2][3] = kernel_id;

        let mosaic = self.normalize.encode(device, enc, raw, &params)?;
        let rgb = match self.kernel {
            ZoomKernel::Rcd(p) => p.encode(device, enc, &mosaic, &params, algo),
            ZoomKernel::Hq(p) => p.encode(device, enc, &mosaic, &params, algo),
            ZoomKernel::Markesteijn1(p, tables) => {
                p.encode_m1(device, enc, &mosaic, &params, algo, tables)
            }
            ZoomKernel::Markesteijn3(p, tables) => {
                p.encode_m3(device, enc, &mosaic, &params, algo, tables)
            }
        }?;
        let rgb = highlight(enc, &mosaic, rgb)?;
        let padded = self
            .finalize
            .encode(device, enc, &rgb, &mosaic, &params, algo)?;

        let core = texture(
            device,
            (w, h, 1),
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
        );
        let mut src = padded.as_image_copy();
        src.origin = wgpu::Origin3d {
            x: halo,
            y: halo,
            z: 0,
        };
        enc.copy_texture_to_texture(src, core.as_image_copy(), core.size());
        Ok(core)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-DEMOS-005: VRAM giả lập lỗi ⇒ tile 1024 → 512 → 256 → hết.
    #[test]
    fn tile_ladder_shrinks_then_gives_up() {
        let mut tried = Vec::new();
        let none = tile_ladder(1024, |t| {
            tried.push(t);
            None::<()>
        });
        assert_eq!((none, tried), (None, vec![1024, 512, 256]));
        assert_eq!(tile_ladder(1024, |t| (t <= 512).then_some(t)), Some(512));
        assert_eq!(tile_ladder(256, |_| None::<()>), None);
    }

    // TC-UNIT-DEMOS-005: tile 768 (HQ trên Tier B/C) cũng dừng ở 256, không xuống 192.
    #[test]
    fn tile_ladder_from_768_stops_at_min() {
        let mut tried = Vec::new();
        let none = tile_ladder(768, |t| {
            tried.push(t);
            None::<()>
        });
        assert_eq!((none, tried), (None, vec![768, 384, 256]));
    }
}
