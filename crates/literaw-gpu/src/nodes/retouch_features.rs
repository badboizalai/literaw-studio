//! SPEC-R04 pixel pass on one face ROI. The caller supplies local fields and the accepted
//! layer scales computed on the common ROI, then may dispatch any subrectangle of it.

use wgpu::util::DeviceExt;

pub const FEATURES_WGSL: &str = concat!(
    include_str!("../../shaders/color/oklab.wgsl"),
    include_str!("../../shaders/retouch/features.wgsl"),
);

/// The R04 64-byte wire layout. Amounts and opacities are normalized to [0, 1],
/// and lip saturation to [-1, 1].
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FeatureUniforms {
    pub s_brighten: f32,
    pub s_vessel: f32,
    pub s_detail: f32,
    pub s_teeth: f32,
    pub lip_sat: f32,
    pub lip_hue_rad: f32,
    pub lip_gloss: f32,
    pub iris_lambda: f32,
    pub sclera_c_floor: f32,
    pub teeth_b_floor: f32,
    pub iod_px: f32,
    pub p97_l: f32,
    pub opacity_eye: f32,
    pub opacity_teeth: f32,
    pub opacity_lip: f32,
    pub flags: u32,
}

const _: () = assert!(size_of::<FeatureUniforms>() == 64);

/// Per-face measurements and effective scales after the CIELAB D50 cap solve.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FeatureParameters {
    /// Size of the dispatch rectangle.
    pub size: [u32; 2],
    /// Relative a* gate thresholds in Oklab for the eroded teeth plane.
    pub teeth_gate: [f32; 2],
    /// Sclera median a, median b, effective MAD sigma, padding.
    pub sclera_red: [f32; 4],
    /// Accepted sclera luminance, sclera chroma, vessel and eye detail scales.
    pub eye_scales: [f32; 4],
    /// Accepted teeth luminance and chroma scales.
    pub teeth_scales: [f32; 2],
    /// Twice the robust local residual sigma in lip highlight detection.
    pub lip_highlight_edge: f32,
    pub pad: f32,
}

/// Prepared local fields in the same row order as the Oklab input. Spatial fields
/// must be evaluated over the common ROI before being sliced for tiled processing.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FeatureSample {
    pub sclera: f32,
    /// A04 alpha times the pupil transition weight.
    pub iris: f32,
    pub vesselness: f32,
    pub vessel_l: f32,
    /// Asymmetric dilated and feathered eye mask, before layer opacity.
    pub detail: f32,
    /// Gaussian and 5×5 extrema of the luminance after sclera, iris and vessel edits.
    pub detail_l: f32,
    pub detail_min: f32,
    pub detail_max: f32,
    /// Eroded A04 alpha; zero if the mouth confidence or area gate failed.
    pub teeth: f32,
    /// A04 alpha clipped against the dilated outer-lip polygon.
    pub lips: f32,
    pub lip_l: f32,
    /// 1 inside a protected pupil disk, 0 elsewhere.
    pub pupil: u32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PackedSample {
    vessel_l: f32,
    detail_l: f32,
    detail_min: f32,
    detail_max: f32,
    lip_l: f32,
    alpha: u32,
    eye: u32,
}

impl PackedSample {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(s: &FeatureSample) -> Self {
        let quantize = |value: f32, max: f32| (value.clamp(0.0, 1.0) * max).round() as u32;
        let alpha =
            [s.sclera, s.vesselness, s.teeth, s.lips].map(|value| quantize(value, 255.0) as u8);
        let eye = quantize(s.iris, 32767.0)
            | (u32::from(s.pupil != 0) << 15)
            | (quantize(s.detail, 65535.0) << 16);
        Self {
            vessel_l: s.vessel_l,
            detail_l: s.detail_l,
            detail_min: s.detail_min,
            detail_max: s.detail_max,
            lip_l: s.lip_l,
            alpha: u32::from_le_bytes(alpha),
            eye,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FeatureDispatchError {
    #[error("R04 dispatch requires nonempty, equally sized Oklab and sample buffers")]
    Size,
    #[error("R04 dispatch exceeds the device storage or workgroup limits")]
    DeviceLimit,
}

pub struct RetouchFeatures {
    pass: wgpu::ComputePipeline,
}

impl RetouchFeatures {
    pub const CATCHLIGHT: u32 = 1;
    pub const STRICT_CATCHLIGHT: u32 = 2;
    pub const WARM_TEETH: u32 = 4;

    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("R04 features"),
            source: wgpu::ShaderSource::Wgsl(FEATURES_WGSL.into()),
        });
        let pass = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("R04 features"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { pass }
    }

    /// Packs A04 alpha and local weights for one ROI, retaining f32 neighborhood luminance.
    /// The resulting buffer can be reused across renders when its input fields are unchanged.
    #[must_use]
    pub fn upload_samples(device: &wgpu::Device, samples: &[FeatureSample]) -> wgpu::Buffer {
        let data: Vec<_> = samples.iter().map(PackedSample::new).collect();
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("R04 local fields"),
            contents: bytemuck::cast_slice(&data),
            usage: wgpu::BufferUsages::STORAGE,
        })
    }

    /// Dispatches once on the given ROI. The input and output contain packed `[L, a, b]`
    /// f32 triples. Pass the local fields from [`Self::upload_samples`] in the same row order.
    ///
    /// # Errors
    /// Returns an error if the supplied buffers disagree with the dispatch size or exceed
    /// the available dispatch or storage binding limits.
    pub fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::Buffer,
        auxiliary: &wgpu::Buffer,
        uniforms: FeatureUniforms,
        params: FeatureParameters,
    ) -> Result<wgpu::Buffer, FeatureDispatchError> {
        let [w, h] = params.size;
        let pixels = u64::from(w) * u64::from(h);
        let workgroups = [w.div_ceil(8), h.div_ceil(8)];
        let limits = device.limits();
        if input.size().max(auxiliary.size()) > limits.max_storage_buffer_binding_size
            || workgroups[0].max(workgroups[1]) > limits.max_compute_workgroups_per_dimension
        {
            return Err(FeatureDispatchError::DeviceLimit);
        }
        if pixels == 0
            || pixels.checked_mul(size_of::<[f32; 3]>() as u64) != Some(input.size())
            || pixels.checked_mul(size_of::<PackedSample>() as u64) != Some(auxiliary.size())
        {
            return Err(FeatureDispatchError::Size);
        }
        let init = |contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("R04 parameters"),
                contents,
                usage,
            })
        };
        let uniforms = init(bytemuck::bytes_of(&uniforms), wgpu::BufferUsages::UNIFORM);
        let params = init(bytemuck::bytes_of(&params), wgpu::BufferUsages::STORAGE);
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("R04 Oklab output"),
            size: input.size(),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let entries = [
            (0, &uniforms),
            (1, &params),
            (2, input),
            (3, auxiliary),
            (4, &output),
        ]
        .map(|(binding, buffer)| wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("R04 features"),
            layout: &self.pass.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pass);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(workgroups[0], workgroups[1], 1);
        Ok(output)
    }
}
