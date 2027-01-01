//! SPEC-R05 storage-buffer dispatches for warp and manual brush dabs.

use wgpu::util::DeviceExt;

pub const WARP_WGSL: &str = include_str!("../../shaders/retouch/warp.wgsl");
pub const DAB_WGSL: &str = include_str!("../../shaders/retouch/manual_dab.wgsl");
pub const MAX_TILE_FACES: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum LiquifyGpuError {
    #[error("invalid R05 dispatch dimensions or fields")]
    Input,
    #[error("R05 dispatch exceeds device storage or workgroup limits")]
    DeviceLimit,
}

/// 48 bytes of R05 WarpUniforms followed by the coefficient buffer offset.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WarpFace {
    pub uniforms: [u32; 12],
    pub offset: u32,
    pub padding: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct WarpTile {
    source: [u32; 4],
    output: [u32; 4],
    manual_size: [u32; 2],
    manual_long_px: f32,
    filter: u32,
    face_count: u32,
    padding: [u32; 3],
}

pub struct WarpInput<'a> {
    /// Global source and output rectangles as [x, y, width, height].
    pub source: [u32; 4],
    pub output: [u32; 4],
    pub faces: &'a [WarpFace],
    pub coefficients: &'a [[f32; 2]],
    pub manual: ManualSource<'a>,
    pub manual_size: [u32; 2],
    pub manual_long_px: f32,
    pub lanczos: bool,
}

pub enum ManualSource<'a> {
    Host(&'a [[f32; 2]]),
    /// A grid already on the device, for example the output of `ManualDab::encode`.
    Device(&'a wgpu::Buffer),
}

pub struct Warp(wgpu::ComputePipeline);

impl Warp {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        Self(pipeline(device, "R05 warp", WARP_WGSL))
    }

    /// Encodes a warp of packed f32 RGBA pixels, returning a tightly packed output buffer.
    ///
    /// # Errors
    /// Returns an error for invalid tile bounds, buffer lengths or device limits.
    pub fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::Buffer,
        plan: &WarpInput<'_>,
    ) -> Result<wgpu::Buffer, LiquifyGpuError> {
        let [x, y, w, h] = plan.output;
        let [sx, sy, sw, sh] = plan.source;
        let [mw, mh] = plan.manual_size;
        let manual_bytes = u64::from(mw)
            .saturating_mul(u64::from(mh))
            .saturating_mul(8);
        let manual_valid = match plan.manual {
            ManualSource::Host(values) => size_of_val(values) as u64 == manual_bytes,
            ManualSource::Device(buffer) => {
                manual_bytes > 0
                    && buffer.size() == manual_bytes
                    && buffer.usage().contains(wgpu::BufferUsages::STORAGE)
            }
        };
        let face_count = u32::try_from(plan.faces.len()).map_err(|_| LiquifyGpuError::Input)?;
        if x < sx
            || y < sy
            || u64::from(x) + u64::from(w) > u64::from(sx) + u64::from(sw)
            || u64::from(y) + u64::from(h) > u64::from(sy) + u64::from(sh)
            || plan.faces.len() > MAX_TILE_FACES
            || !manual_valid
            || plan.faces.iter().any(|face| {
                let side = u64::from(face.uniforms[6]);
                let available = plan.coefficients.len() as u64;
                !(2..=u64::from(u16::MAX)).contains(&side)
                    || u64::from(face.offset) + (side + 2) * (side + 2) > available
            })
            || (mw > 0
                && (mh == 0 || !plan.manual_long_px.is_finite() || plan.manual_long_px <= 0.0))
            || (mw == 0 && mh != 0)
        {
            return Err(LiquifyGpuError::Input);
        }
        let src_size = storage_size(device, [sw, sh], 16)?;
        let dst_size = storage_size(device, [w, h], 16)?;
        let limit = device.limits().max_storage_buffer_binding_size;
        if input.size() != src_size || !input.usage().contains(wgpu::BufferUsages::STORAGE) {
            return Err(LiquifyGpuError::Input);
        }
        if size_of_val(plan.coefficients) as u64 > limit
            || manual_bytes > limit
            || device.limits().max_storage_buffers_per_shader_stage < 5
        {
            return Err(LiquifyGpuError::DeviceLimit);
        }
        let label = "R05 warp";
        let tile = WarpTile {
            source: plan.source,
            output: plan.output,
            manual_size: plan.manual_size,
            manual_long_px: plan.manual_long_px,
            filter: u32::from(plan.lanczos),
            face_count,
            padding: [0; 3],
        };
        let params = upload(
            device,
            label,
            bytemuck::bytes_of(&tile),
            wgpu::BufferUsages::UNIFORM,
        );
        let storage = |data: &[u8]| {
            let zero = [0; 64];
            upload(
                device,
                label,
                if data.is_empty() { &zero } else { data },
                wgpu::BufferUsages::STORAGE,
            )
        };
        let faces = storage(bytemuck::cast_slice(plan.faces));
        let coefficients = storage(bytemuck::cast_slice(plan.coefficients));
        let uploaded;
        let manual = match plan.manual {
            ManualSource::Host(values) => {
                uploaded = storage(bytemuck::cast_slice(values));
                &uploaded
            }
            ManualSource::Device(buffer) => buffer,
        };
        let output = output_buffer(device, label, dst_size);
        dispatch(
            device,
            encoder,
            &self.0,
            label,
            [w, h],
            &[&params, input, &output, &faces, &coefficients, manual],
        );
        Ok(output)
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DabParams {
    pub size: [u32; 2],
    pub center: [f32; 2],
    pub delta: [f32; 2],
    pub radius: f32,
    /// Pressure in [0, 1] times the scale accepted by the CPU Jacobian limiter.
    pub strength: f32,
    /// Maximum displacement in normalized long-edge units.
    pub limit: f32,
    /// 0 Push, 1 Pucker, 2 Bloat, 3 Reconstruct.
    pub mode: u32,
}

pub struct ManualDab(wgpu::ComputePipeline);

impl ManualDab {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        Self(pipeline(device, "R05 manual dab", DAB_WGSL))
    }

    /// Encodes an already limited dab. Input and output are packed f32 displacement pairs.
    ///
    /// # Errors
    /// Returns an error for invalid parameters or a grid that exceeds device limits.
    pub fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::Buffer,
        dab: DabParams,
    ) -> Result<wgpu::Buffer, LiquifyGpuError> {
        let size = storage_size(device, dab.size, 8)?;
        if input.size() != size
            || !input.usage().contains(wgpu::BufferUsages::STORAGE)
            || !(0.0..=1.0).contains(&dab.strength)
            || !dab.radius.is_finite()
            || dab.radius <= 0.0
            || !dab.limit.is_finite()
            || dab.limit < 0.0
            || dab.mode > 3
            || !dab.center.into_iter().chain(dab.delta).all(f32::is_finite)
        {
            return Err(LiquifyGpuError::Input);
        }
        let label = "R05 manual dab";
        let params = upload(
            device,
            label,
            bytemuck::bytes_of(&dab),
            wgpu::BufferUsages::UNIFORM,
        );
        let output = output_buffer(device, label, size);
        dispatch(
            device,
            encoder,
            &self.0,
            label,
            dab.size,
            &[&params, input, &output],
        );
        Ok(output)
    }
}

fn pipeline(device: &wgpu::Device, label: &str, source: &'static str) -> wgpu::ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn storage_size(
    device: &wgpu::Device,
    [w, h]: [u32; 2],
    stride: u64,
) -> Result<u64, LiquifyGpuError> {
    if w == 0 || h == 0 {
        return Err(LiquifyGpuError::Input);
    }
    let limits = device.limits();
    let bytes = (u64::from(w) * u64::from(h)).saturating_mul(stride);
    if w.max(h).div_ceil(8) > limits.max_compute_workgroups_per_dimension
        || bytes
            > limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
    {
        return Err(LiquifyGpuError::DeviceLimit);
    }
    Ok(bytes)
}

fn upload(
    device: &wgpu::Device,
    label: &str,
    contents: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents,
        usage,
    })
}

fn output_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

fn dispatch(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::ComputePipeline,
    label: &str,
    [w, h]: [u32; 2],
    buffers: &[&wgpu::Buffer],
) {
    let entries: Vec<_> = (0u32..)
        .zip(buffers)
        .map(|(binding, buffer)| wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        })
        .collect();
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some(label),
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
}
