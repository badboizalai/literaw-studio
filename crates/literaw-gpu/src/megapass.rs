//! Color Mega-Pass (IMP-GPU-008): `color/color_mega.wgsl`, các point-op màu gộp một pass.
//! Hiện có N09 (SPEC-P06), N11, N12 (SPEC-P07) và N13 (SPEC-P08; tham chiếu CPU `LookResolved::apply` của
//! literaw-core).

use std::collections::HashMap;
use std::sync::Arc;

use literaw_color::drt::{DRT_V1, gpu_params, inverse};
use literaw_color::lut::{CubeFile, LookParamsGpu};
use wgpu::util::DeviceExt;

use crate::lut_cache::{GpuLut, SpacedLut};

pub const MEGA_WGSL: &str = concat!(
    include_str!("../shaders/color/common.wgsl"),
    include_str!("../shaders/color/vibsat.wgsl"),
    include_str!("../shaders/color/oklab.wgsl"),
    include_str!("../shaders/color/hsl.wgsl"),
    include_str!("../shaders/color/grading.wgsl"),
    include_str!("../shaders/color/transfer.wgsl"),
    include_str!("../shaders/color/curve.wgsl"),
    include_str!("../shaders/color/lut3d.wgsl"),
    include_str!("../shaders/color/skin.wgsl"),
    include_str!("../shaders/color/look.wgsl"),
    include_str!("../shaders/color/color_mega.wgsl"),
);
const WG: u32 = 16;
/// Độ dài LUT N09 (`CurveResolved::bake` của literaw-core): 3 kênh × 4096.
pub const CURVE_LUT_LEN: usize = 3 * 4096;
/// `size_of::<HslParamsGpu>()` và offset của `consts.z` (`has_hsl`), `consts.w` (`has_vibsat`).
pub const HSL_PARAMS_SIZE: usize = 224;
const HAS_HSL_AT: usize = 200;
const HAS_VIBSAT_AT: usize = 204;
/// `size_of::<GradingParamsGpu>()` và offset của `masks.w` (`has_grading`).
pub const GRADING_PARAMS_SIZE: usize = 96;
const HAS_GRADING_AT: usize = 60;

/// Tham số N13. Chuỗi 0–2 LUT: film sim trước, LUT người dùng sau (REQ-P08-11).
/// `first = None` hợp lệ khi `skin_scope = 1` (`color_stack`) và `skin_protect > 0` (REQ-P08-30).
pub struct Look<'a> {
    pub first: Option<SpacedLut>,
    pub second: Option<SpacedLut>,
    /// a = `look.amount`/100 ∈ [0, 2], áp một lần cho cả chuỗi; 0 ⇒ bỏ qua LUT.
    pub amount: f32,
    /// k = `look.skin_protect`/100 ∈ [0, 1].
    pub skin_protect: f32,
    /// 0 = `lut` (REQ-P08-10), 1 = `color_stack` (REQ-P08-30).
    pub skin_scope: u32,
    /// Mask da AI (M04), kênh R, cùng cỡ ảnh vào.
    pub mask: Option<&'a wgpu::Texture>,
}

impl Look<'_> {
    fn is_active(&self) -> bool {
        (self.first.is_some() && self.amount != 0.0)
            || (self.skin_scope == 1 && self.skin_protect > 0.0)
    }

    fn params(&self, lut_entry: Option<&SpacedLut>) -> LookParamsGpu {
        match lut_entry {
            Some((lut, input_space)) => LookParamsGpu {
                domain_min: lut.domain[0],
                domain_max: lut.domain[1],
                amount: self.amount,
                skin_k: self.skin_protect,
                size3d: lut.size3d,
                size1d: lut.size1d,
                input_space: *input_space,
                has_mask: u32::from(self.mask.is_some()),
                enabled: 1,
                skin_scope: self.skin_scope,
            },
            None => LookParamsGpu {
                amount: self.amount,
                skin_k: self.skin_protect,
                has_mask: u32::from(self.mask.is_some()),
                enabled: 0,
                skin_scope: self.skin_scope,
                ..bytemuck::Zeroable::zeroed()
            },
        }
    }
}

/// Mega-Pass cho một `wgpu::Device`; pipeline của mỗi tổ hợp node được biên dịch khi cần lần đầu.
pub struct MegaPass {
    module: wgpu::ShaderModule,
    store: wgpu::TextureFormat,
    /// Khóa: (`HAS_CURVE`, `HAS_VIBSAT`, `HAS_HSL`, `HAS_GRADING`,
    /// `HAS_LOOK`).
    pipelines: HashMap<[bool; 5], wgpu::ComputePipeline>,
    /// `GradingParamsGpu` đặt bởi `set_grading`; toàn 0 ⇒ N12 tắt.
    grading: [u8; GRADING_PARAMS_SIZE],
    drt: wgpu::Buffer,
    /// `CurveParams`: chỉ gồm hằng số của DRT v1.
    curve: wgpu::Buffer,
    /// Thế chỗ LUT N09 khi `HAS_CURVE` tắt.
    no_curve: wgpu::Buffer,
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
            grading: [0; GRADING_PARAMS_SIZE],
            drt: uniform(device, bytemuck::cast_slice(&gpu_params(&DRT_V1))),
            curve: uniform(device, bytemuck::cast_slice(&curve_params())),
            no_curve: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("color_mega no curve"),
                size: size_of::<[f32; CURVE_LUT_LEN]>() as u64,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            }),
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

    /// `GradingParamsGpu` của N12 cho các lần `encode` sau đó; nhánh bật theo `masks.w`.
    /// `None` ⇒ tắt. Cùng quy tắc tách pass như `hsl`.
    pub fn set_grading(&mut self, grading: Option<&[u8; GRADING_PARAMS_SIZE]>) {
        self.grading = grading.copied().unwrap_or([0; GRADING_PARAMS_SIZE]);
    }

    /// Tạo texture đích phù hợp để tái dùng qua nhiều lần [`Self::encode_into`], tránh cấp phát
    /// lại texture 24 MP mỗi khung hình.
    #[must_use]
    pub fn create_output(&self, device: &wgpu::Device, size: wgpu::Extent3d) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("color_mega"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.store,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    /// Ghi pass cho `src` (working) vào `enc`; trả texture working cùng cỡ, A = 1.
    ///
    /// `curve` là LUT N09, `None` khi `is_identity` (literaw-core). N10/N10D nằm giữa N09 và N11: khi một
    /// trong hai bật, gọi riêng với chỉ `curve` trước N10, rồi gọi lại với `curve = None` sau N10D.
    ///
    /// `hsl` là `HslParamsGpu` (literaw-core; crate này không phụ thuộc core được), nhánh N11 bật theo
    /// `consts.z`, `consts.w` của nó. `None` ⇒ bỏ qua node đó.
    pub fn encode(
        &mut self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        curve: Option<&[f32; CURVE_LUT_LEN]>,
        hsl: Option<&[u8; HSL_PARAMS_SIZE]>,
        look: Option<&Look<'_>>,
    ) -> wgpu::Texture {
        let out = self.create_output(device, src.size());
        self.encode_into(device, enc, src, &out, curve, hsl, look);
        out
    }

    /// Như [`Self::encode`], nhưng ghi vào texture đích `dst` đã cấp phát sẵn (cùng kích thước và
    /// định dạng `store`, tạo bằng [`Self::create_output`]).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_into(
        &mut self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
        curve: Option<&[f32; CURVE_LUT_LEN]>,
        hsl: Option<&[u8; HSL_PARAMS_SIZE]>,
        look: Option<&Look<'_>>,
    ) {
        debug_assert_eq!(dst.size(), src.size());
        debug_assert_eq!(dst.format(), self.store);
        let hsl = hsl.unwrap_or(&[0; HSL_PARAMS_SIZE]);
        let flag = |at: usize| bytemuck::pod_read_unaligned::<f32>(&hsl[at..at + 4]) != 0.0;
        let look = look.filter(|l| l.is_active());
        let has = [
            curve.is_some(),
            flag(HAS_VIBSAT_AT),
            flag(HAS_HSL_AT),
            bytemuck::pod_read_unaligned::<f32>(&self.grading[HAS_GRADING_AT..][..4]) != 0.0,
            look.is_some(),
        ];
        let pipeline = self
            .pipelines
            .entry(has)
            .or_insert_with(|| compile(device, &self.module, has));

        // Layout tự suy cần mọi binding, kể cả của nhánh tắt.
        let off = bytemuck::Zeroable::zeroed();
        let first_entry = look.and_then(|l| l.first.as_ref());
        let second_entry = look.and_then(|l| l.second.as_ref());
        let params = [
            look.map_or(off, |l| l.params(first_entry)),
            look.zip(second_entry)
                .map_or(off, |(l, s)| l.params(Some(s))),
        ]
        .map(|p| uniform(device, bytemuck::bytes_of(&p)));
        let first = first_entry.map_or(&self.no_lut, |s| &s.0);
        let second = second_entry.map_or(&self.no_lut, |s| &s.0);
        let mask = look.and_then(|l| l.mask).unwrap_or(&self.no_mask);
        let hsl = uniform(device, hsl);
        let grading = uniform(device, &self.grading);
        let curve = curve.map(|lut| curve_lut(device, lut));
        let curve = curve.as_ref().unwrap_or(&self.no_curve);
        let views = [src, dst, &first.lut3d, mask, &second.lut3d]
            .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let view = |i: usize| wgpu::BindingResource::TextureView(&views[i]);
        let groups = [
            (0, vec![(0, view(0)), (1, view(1))]),
            (
                1,
                vec![
                    (0, self.drt.as_entire_binding()),
                    (2, self.curve.as_entire_binding()),
                    (3, curve.as_entire_binding()),
                    (4, hsl.as_entire_binding()),
                    (5, grading.as_entire_binding()),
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
    }
}

/// Pipeline cho tổ hợp node `has`, thứ tự như khóa của `MegaPass::pipelines`.
fn compile(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    has: [bool; 5],
) -> wgpu::ComputePipeline {
    let [curve, vibsat, hsl, grading, look] = has.map(|b| f64::from(u8::from(b)));
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("color_mega"),
        layout: None,
        module,
        entry_point: Some("color_mega"),
        compilation_options: wgpu::PipelineCompilationOptions {
            constants: &[
                ("HAS_CURVE", curve),
                ("HAS_VIBSAT", vibsat),
                ("HAS_HSL", hsl),
                ("HAS_GRADING", grading),
                ("HAS_LOOK", look),
            ],
            ..Default::default()
        },
        cache: None,
    })
}

/// `CurveParamsGpu` (literaw-core): (`has_curve`, `clamp_count_enable`, `lut_size`, `impl`), rồi
/// (`y_max`, `v_max`, 0, 0) dạng bit f32.
#[allow(clippy::cast_possible_truncation)] // hằng f64 sang f32 của uniform
fn curve_params() -> [u32; 8] {
    let y_max = DRT_V1.y_max as f32;
    // Xám giữ nguyên là xám qua DRT ⇒ nghịch đảo tại xám y_max chính là v_max = T⁻¹(y_max).
    let v_max = inverse([y_max; 3], &DRT_V1)[0];
    [1, 0, 4096, 1, y_max.to_bits(), v_max.to_bits(), 0, 0]
}

fn curve_lut(device: &wgpu::Device, lut: &[f32; CURVE_LUT_LEN]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("color_mega curve lut"),
        contents: bytemuck::cast_slice(lut),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

fn uniform(device: &wgpu::Device, contents: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("color_mega uniform"),
        contents,
        usage: wgpu::BufferUsages::UNIFORM,
    })
}
