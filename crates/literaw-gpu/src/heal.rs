//! N04R compute on a resolved linear ROI. The caller supplies the CPU reference
//! and parity policy because literaw-retouch depends on this crate.

use wgpu::util::DeviceExt;

use crate::develop::{DevelopError, DevelopGpu, Uniform, failed};

const WG: u32 = 8;
const GRID_CELL_BYTES: u64 = 48;
const RGBA_BYTES: u64 = 16;
const MAX_BYTES: u64 = 128_000_000;
const MAX_CYCLES: u32 = 20;
const TOL_SQUARED: f64 = 1e-8;
const CLONE: &str = include_str!("shaders/heal/clone.wgsl");
const POISSON: &str = include_str!("shaders/heal/poisson_rb.wgsl");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealMode {
    Clone,
    Poisson,
}

/// Original ROI including source pixels and the stencil halo. Alpha is the
/// rasterized feather × opacity in the same coordinates. Offset is source −
/// destination in pixels at the level being rendered.
pub struct HealRoi<'a> {
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [[f32; 4]],
    pub alpha: &'a [f32],
    pub offset: [f32; 2],
    pub mode: HealMode,
}

/// A finished rectangle in the source level, including any unchanged pixels
/// within it. Compute overlapping patches in edit order on the updated input.
pub struct HealPatch<'a> {
    pub origin: [u32; 2],
    pub size: [u32; 2],
    pub rgba: &'a [[f32; 4]],
}

/// Use a GPU candidate only if it passes the caller's parity policy
/// (relative RGB ≤ 1e-3 and ΔE00 ≤ 0.5 in the image's colour space).
///
/// # Errors
/// Propagates errors from the CPU reference when that path is needed.
pub fn heal_or_cpu<E>(
    gpu: Option<&DevelopGpu>,
    roi: &HealRoi<'_>,
    accepts_gpu: impl FnOnce(&[[f32; 4]]) -> bool,
    cpu: impl FnOnce() -> Result<Vec<[f32; 4]>, E>,
) -> Result<Vec<[f32; 4]>, E> {
    if let Some(gpu) = gpu
        && let Ok(candidate) = gpu.heal_roi(roi)
        && accepts_gpu(&candidate)
    {
        return Ok(candidate);
    }
    cpu()
}

impl HealRoi<'_> {
    pub(crate) fn bounds(&self, limits: &wgpu::Limits) -> Result<Option<[u32; 4]>, DevelopError> {
        let [w, h] = [self.width, self.height];
        let n = u64::from(w) * u64::from(h);
        if w == 0 || h == 0 || n != self.rgba.len() as u64 || n != self.alpha.len() as u64 {
            return Err(DevelopError::Limit("invalid heal ROI dimensions"));
        }
        if [w, h].iter().any(|&v| {
            v > limits.max_texture_dimension_2d
                || v.div_ceil(WG) > limits.max_compute_workgroups_per_dimension
        }) || limits.max_storage_buffers_per_shader_stage < 4
            || n > MAX_BYTES / RGBA_BYTES
        {
            return Err(DevelopError::Limit("heal ROI dimensions or storage"));
        }
        if self.offset.iter().any(|x| !x.is_finite())
            || self.rgba.iter().flatten().any(|v| !v.is_finite())
        {
            return Err(DevelopError::Limit("invalid heal ROI pixels or offset"));
        }

        let threshold = if self.mode == HealMode::Clone {
            0.0
        } else {
            0.01
        };
        let [dx, dy] = self.offset.map(f64::from);
        let mut bounds = [w, h, 0, 0];
        for y in 0..h {
            for x in 0..w {
                let a = self.alpha[y as usize * w as usize + x as usize];
                if !(0.0..=1.0).contains(&a) {
                    return Err(DevelopError::Limit("invalid heal alpha"));
                }
                if a <= threshold {
                    continue;
                }
                if !(0.0..=f64::from(w - 1)).contains(&(f64::from(x) + dx))
                    || !(0.0..=f64::from(h - 1)).contains(&(f64::from(y) + dy))
                {
                    return Err(DevelopError::Limit("heal source outside ROI"));
                }
                bounds[0] = bounds[0].min(x);
                bounds[1] = bounds[1].min(y);
                bounds[2] = bounds[2].max(x + 1);
                bounds[3] = bounds[3].max(y + 1);
            }
        }
        Ok((bounds[2] > 0).then_some(bounds))
    }
}

pub(crate) struct HealGpu {
    layout: wgpu::BindGroupLayout,
    clone: wgpu::ComputePipeline,
    poisson: Poisson,
}

struct Poisson {
    init_fine: wgpu::ComputePipeline,
    init_coarse: wgpu::ComputePipeline,
    red: wgpu::ComputePipeline,
    black: wgpu::ComputePipeline,
    residual: wgpu::ComputePipeline,
    restrict: wgpu::ComputePipeline,
    coarse: wgpu::ComputePipeline,
    prolongate: wgpu::ComputePipeline,
    norms: wgpu::ComputePipeline,
    blend: wgpu::ComputePipeline,
}

#[derive(Clone, Copy)]
struct Level {
    size: [u32; 2],
    start: u32,
}

impl Level {
    fn uniform(self) -> [u32; 4] {
        [self.size[0], self.size[1], self.start, 0]
    }

    fn end(self) -> u32 {
        self.start + self.size[0] * self.size[1]
    }

    fn groups(self) -> [u32; 2] {
        self.size.map(|n| n.div_ceil(WG))
    }
}

impl HealGpu {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let entries = (0..5)
            .map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: match binding {
                        2 => wgpu::BufferBindingType::Uniform,
                        _ => wgpu::BufferBindingType::Storage {
                            read_only: binding < 2,
                        },
                    },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            })
            .collect::<Vec<_>>();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("N04R"),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("N04R"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("heal/clone"),
            source: wgpu::ShaderSource::Wgsl(format!("{CLONE}\n{POISSON}").into()),
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            layout,
            clone: pipeline("clone_roi"),
            poisson: Poisson {
                init_fine: pipeline("init_fine"),
                init_coarse: pipeline("init_coarse"),
                red: pipeline("red"),
                black: pipeline("black"),
                residual: pipeline("fine_residual"),
                restrict: pipeline("restrict_residual"),
                coarse: pipeline("solve_coarse"),
                prolongate: pipeline("prolongate"),
                norms: pipeline("norms"),
                blend: pipeline("blend_roi"),
            },
        }
    }

    pub(crate) fn run(
        &self,
        host: &DevelopGpu,
        roi: &HealRoi<'_>,
        [x, y, right, bottom]: [u32; 4],
    ) -> Result<Vec<[f32; 4]>, DevelopError> {
        let device = host.device();
        let limits = device.limits();
        let size = [roi.width, roi.height];
        let mut level = Level {
            size: [right - x, bottom - y],
            start: 0,
        };
        // Clone needs no multigrid data. The common layout still binds one cell.
        let mut levels = vec![level];
        if roi.mode == HealMode::Poisson {
            while level.size[0].max(level.size[1]) > 8 {
                level = Level {
                    size: level.size.map(|v| (v / 2).max(1)),
                    start: level.end(),
                };
                levels.push(level);
            }
        }

        let image_size = roi.rgba.len() as u64 * RGBA_BYTES;
        let (grid_size, norm_size) = if roi.mode == HealMode::Poisson {
            let [gx, gy] = levels[0].groups();
            (
                u64::from(level.end()) * GRID_CELL_BYTES,
                u64::from(gx) * u64::from(gy) * RGBA_BYTES * 2,
            )
        } else {
            (GRID_CELL_BYTES, 0)
        };
        let output_size = image_size.max(norm_size);
        let alpha_size = roi.alpha.len() as u64 * 4;
        let storage = [image_size, alpha_size, grid_size, output_size];
        if storage
            .iter()
            .any(|&v| v > limits.max_storage_buffer_binding_size)
            || storage.into_iter().sum::<u64>() + output_size + norm_size > MAX_BYTES
            || output_size.max(grid_size) > limits.max_buffer_size
        {
            return Err(DevelopError::Limit("heal GPU buffer budget"));
        }

        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let upload = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let storage = wgpu::BufferUsages::STORAGE;
        let image = upload("heal image", bytemuck::cast_slice(roi.rgba), storage);
        let alpha = upload("heal alpha", bytemuck::cast_slice(roi.alpha), storage);
        let grid = buffer("heal grids", grid_size, storage);
        let output = buffer(
            "heal output",
            output_size,
            storage | wgpu::BufferUsages::COPY_SRC,
        );
        let binds = levels
            .iter()
            .enumerate()
            .map(|(i, level)| {
                let params = [
                    [roi.width, roi.height, x, y],
                    [roi.offset[0].to_bits(), roi.offset[1].to_bits(), 0, 0],
                    level.uniform(),
                    levels.get(i + 1).map_or([0; 4], |next| next.uniform()),
                ];
                self.bind_level(device, &params, [&image, &alpha, &output, &grid])
            })
            .collect::<Vec<_>>();

        let readback_usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
        let pipeline = if roi.mode == HealMode::Poisson {
            let readback = buffer("heal norms readback", norm_size, readback_usage);
            self.poisson
                .solve(host, &levels, &binds, &output, &readback)?;
            &self.poisson.blend
        } else {
            &self.clone
        };
        let mut enc = encoder(device);
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_bind_group(0, &binds[0], &[]);
            dispatch(&mut pass, pipeline, size.map(|n| n.div_ceil(WG)));
        }

        let readback = buffer("heal ROI readback", image_size, readback_usage);
        enc.copy_buffer_to_buffer(&output, 0, &readback, 0, image_size);
        host.submit_and_wait(enc, &readback)?;
        let mapped = readback.slice(..).get_mapped_range().map_err(failed)?;
        let rgba = bytemuck::cast_slice::<u8, [f32; 4]>(&mapped);
        if rgba.iter().flatten().any(|v| !v.is_finite()) {
            return Err(DevelopError::Limit("non-finite heal GPU result"));
        }
        Ok(rgba.to_vec())
    }

    fn bind_level(
        &self,
        device: &wgpu::Device,
        params: &Uniform<4>,
        [image, alpha, output, grid]: [&wgpu::Buffer; 4],
    ) -> wgpu::BindGroup {
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("heal parameters"),
            contents: bytemuck::bytes_of(params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let entries = (0..)
            .zip([image, alpha, &uniform, output, grid])
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect::<Vec<_>>();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("heal level"),
            layout: &self.layout,
            entries: &entries,
        })
    }
}

impl Poisson {
    fn solve(
        &self,
        host: &DevelopGpu,
        levels: &[Level],
        binds: &[wgpu::BindGroup],
        output: &wgpu::Buffer,
        readback: &wgpu::Buffer,
    ) -> Result<(), DevelopError> {
        let last = levels.len() - 1;
        for cycle in 0..MAX_CYCLES {
            let mut enc = encoder(host.device());
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
                if cycle == 0 {
                    pass.set_bind_group(0, &binds[0], &[]);
                    dispatch(&mut pass, &self.init_fine, levels[0].groups());
                    for i in 0..last {
                        pass.set_bind_group(0, &binds[i], &[]);
                        dispatch(&mut pass, &self.init_coarse, levels[i + 1].groups());
                    }
                }
                for i in 0..last {
                    pass.set_bind_group(0, &binds[i], &[]);
                    let groups = levels[i].groups();
                    self.smooth(&mut pass, groups);
                    dispatch(&mut pass, &self.residual, groups);
                    dispatch(&mut pass, &self.restrict, levels[i + 1].groups());
                }
                pass.set_bind_group(0, &binds[last], &[]);
                dispatch(&mut pass, &self.coarse, [1, 1]);
                for i in (0..last).rev() {
                    pass.set_bind_group(0, &binds[i], &[]);
                    let groups = levels[i].groups();
                    dispatch(&mut pass, &self.prolongate, groups);
                    self.smooth(&mut pass, groups);
                }
                pass.set_bind_group(0, &binds[0], &[]);
                dispatch(&mut pass, &self.norms, levels[0].groups());
            }
            enc.copy_buffer_to_buffer(output, 0, readback, 0, readback.size());
            host.submit_and_wait(enc, readback)?;
            let converged = converged(readback)?;
            readback.unmap();
            if converged {
                return Ok(());
            }
        }
        Err(DevelopError::Limit("heal Poisson exceeded 20 V-cycles"))
    }

    fn smooth(&self, pass: &mut wgpu::ComputePass<'_>, groups: [u32; 2]) {
        for _ in 0..2 {
            dispatch(pass, &self.red, groups);
            dispatch(pass, &self.black, groups);
        }
    }
}

fn converged(readback: &wgpu::Buffer) -> Result<bool, DevelopError> {
    let mapped = readback.slice(..).get_mapped_range().map_err(failed)?;
    let mut sums = [0.0; 8];
    for pair in bytemuck::cast_slice::<u8, [f32; 8]>(&mapped) {
        for (sum, value) in sums.iter_mut().zip(pair) {
            *sum += f64::from(*value);
        }
    }
    if sums.iter().any(|v| !v.is_finite()) {
        return Err(DevelopError::Limit("non-finite heal GPU residual"));
    }
    Ok((0..3).all(|c| sums[c] <= TOL_SQUARED * sums[c + 4]))
}

fn encoder(device: &wgpu::Device) -> wgpu::CommandEncoder {
    device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("N04R"),
    })
}

fn dispatch(pass: &mut wgpu::ComputePass<'_>, pipeline: &wgpu::ComputePipeline, [x, y]: [u32; 2]) {
    pass.set_pipeline(pipeline);
    pass.dispatch_workgroups(x, y, 1);
}
