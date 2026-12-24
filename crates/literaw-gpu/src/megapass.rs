//! Color Mega-Pass (IMP-GPU-008): `color/color_mega.wgsl`, các point-op màu gộp một pass.
//! Hiện có N11 (SPEC-P07) và N13 (SPEC-P08; tham chiếu CPU `LookResolved::apply` của literaw-core).

use std::collections::HashMap;
use std::sync::Arc;

use literaw_color::drt::{DRT_V1, gpu_params};
use literaw_color::lut::{CubeFile, LookParamsGpu};
use wgpu::util::DeviceExt;

use crate::lut_cache::{GpuLut, SpacedLut};

pub const MEGA_WGSL: &str = concat!(
    include_str!("../shaders/color/common.wgsl"),
    include_str!("../shaders/color/vibsat.wgsl"),
    include_str!("../shaders/color/oklab.wgsl"),
    include_str!("../shaders/color/hsl.wgsl"),
    include_str!("../shaders/color/transfer.wgsl"),
    include_str!("../shaders/color/lut3d.wgsl"),
    include_str!("../shaders/color/skin.wgsl"),
    include_str!("../shaders/color/look.wgsl"),
    include_str!("../shaders/color/color_mega.wgsl"),
);
const WG: u32 = 16;
/// `size_of::<HslParamsGpu>()` và offset của `consts.z` (`has_hsl`), `consts.w` (`has_vibsat`).
pub const HSL_PARAMS_SIZE: usize = 224;
const HAS_HSL_AT: usize = 200;
const HAS_VIBSAT_AT: usize = 204;

/// Tham số N13. Chuỗi 1–2 LUT: film sim trước, LUT người dùng sau (REQ-P08-11).
pub struct Look<'a> {
    pub first: SpacedLut,
    pub second: Option<SpacedLut>,
    /// a = `look.amount`/100 ∈ [0, 2], áp một lần cho cả chuỗi; 0 ⇒ bỏ qua N13.
    pub amount: f32,
    /// k = `look.skin_protect`/100 ∈ [0, 1].
    pub skin_protect: f32,
    /// Mask da AI (M04), kênh R, cùng cỡ ảnh vào.
    pub mask: Option<&'a wgpu::Texture>,
}

impl Look<'_> {
    fn params(&self, (lut, input_space): &SpacedLut) -> LookParamsGpu {
        LookParamsGpu {
            domain_min: lut.domain[0],
            domain_max: lut.domain[1],
            amount: self.amount,
            skin_k: self.skin_protect,
            size3d: lut.size3d,
            size1d: lut.size1d,
            input_space: *input_space,
            has_mask: u32::from(self.mask.is_some()),
            enabled: 1,
            skin_scope: 0,
        }
    }
}

/// Mega-Pass cho một `wgpu::Device`; pipeline của mỗi tổ hợp node được biên dịch khi cần lần đầu.
pub struct MegaPass {
    module: wgpu::ShaderModule,
    store: wgpu::TextureFormat,
    /// Khóa: (`HAS_VIBSAT`, `HAS_HSL`, `HAS_LOOK`).
    pipelines: HashMap<[bool; 3], wgpu::ComputePipeline>,
    drt: wgpu::Buffer,
    /// Thế chỗ binding của LUT không dùng.
    no_lut: Arc<GpuLut>,
    no_mask: wgpu::Texture,
}

impl MegaPass {
    /// `store`: `Rgba16Float` cho pipeline; `Rgba32Float` để đo sai số phép tính.
    #[must_use]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, store: wgpu::TextureFormat) -> Self {
        let wgsl = if store == wgpu::TextureFormat::Rgba32Float {
            MEGA_WGSL.replace("<rgba16float, write>", "<rgba32float, write>")
        } else {
            MEGA_WGSL.to_owned()
        };
        let empty = CubeFile {
            title: None,
            shaper: None,
            lut3d: None,
        };
        Self {
            module: device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("color_mega"),
                source: wgpu::ShaderSource::Wgsl(wgsl.into()),
            }),
            store,
            pipelines: HashMap::new(),
            drt: uniform(device, bytemuck::cast_slice(&gpu_params(&DRT_V1))),
            no_lut: Arc::new(GpuLut::upload(device, queue, &empty)),
            no_mask: device.create_texture(&wgpu::TextureDescriptor {
                label: Some("color_mega no mask"),
                size: wgpu::Extent3d::default(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        }
    }

    /// Ghi pass cho `src` (working) vào `enc`; trả texture working cùng cỡ, A = 1.
    ///
    /// `hsl` là `HslParamsGpu` (literaw-core; crate này không phụ thuộc core được), nhánh N11 bật theo
    /// `consts.z`, `consts.w` của nó. `None` ⇒ bỏ qua node đó.
    pub fn encode(
        &mut self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        hsl: Option<&[u8; HSL_PARAMS_SIZE]>,
        look: Option<&Look<'_>>,
    ) -> wgpu::Texture {
        let hsl = hsl.unwrap_or(&[0; HSL_PARAMS_SIZE]);
        let flag = |at: usize| bytemuck::pod_read_unaligned::<f32>(&hsl[at..at + 4]) != 0.0;
        let look = look.filter(|l| l.amount != 0.0);
        let has = [flag(HAS_VIBSAT_AT), flag(HAS_HSL_AT), look.is_some()];
        let pipeline = self.pipelines.entry(has).or_insert_with(|| {
            let [vibsat, hsl, look] = has.map(|b| f64::from(u8::from(b)));
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("color_mega"),
                layout: None,
                module: &self.module,
                entry_point: Some("color_mega"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[("HAS_VIBSAT", vibsat), ("HAS_HSL", hsl), ("HAS_LOOK", look)],
                    ..Default::default()
                },
                cache: None,
            })
        });
        let out = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("color_mega"),
            size: src.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.store,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });

        // Layout tự suy cần mọi binding, kể cả của nhánh tắt.
        let off = bytemuck::Zeroable::zeroed();
        let second = look.and_then(|l| l.second.as_ref());
        let params = [
            look.map_or(off, |l| l.params(&l.first)),
            look.zip(second).map_or(off, |(l, s)| l.params(s)),
        ]
        .map(|p| uniform(device, bytemuck::bytes_of(&p)));
        let first = look.map_or(&self.no_lut, |l| &l.first.0);
        let second = second.map_or(&self.no_lut, |s| &s.0);
        let mask = look.and_then(|l| l.mask).unwrap_or(&self.no_mask);
        let hsl = uniform(device, hsl);
        let views = [src, &out, &first.lut3d, mask, &second.lut3d]
            .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let view = |i: usize| wgpu::BindingResource::TextureView(&views[i]);
        let groups = [
            (0, vec![(0, view(0)), (1, view(1))]),
            (
                1,
                vec![
                    (0, self.drt.as_entire_binding()),
                    (4, hsl.as_entire_binding()),
                ],
            ),
            (
                3,
                vec![
                    (0, params[0].as_entire_binding()),
                    (1, view(2)),
                    (2, first.lut1d.as_entire_binding()),
                    (3, view(3)),
                    (4, params[1].as_entire_binding()),
                    (5, view(4)),
                    (6, second.lut1d.as_entire_binding()),
                ],
            ),
        ];

        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        for (group, entries) in groups {
            let entries: Vec<_> = entries
                .into_iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
                .collect();
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("color_mega"),
                layout: &pipeline.get_bind_group_layout(group),
                entries: &entries,
            });
            pass.set_bind_group(group, &bind, &[]);
        }
        pass.dispatch_workgroups(src.width().div_ceil(WG), src.height().div_ceil(WG), 1);
        drop(pass);
        out
    }
}

fn uniform(device: &wgpu::Device, contents: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("color_mega uniform"),
        contents,
        usage: wgpu::BufferUsages::UNIFORM,
    })
}
