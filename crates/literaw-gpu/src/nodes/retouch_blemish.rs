//! SPEC-R02 LoG response and extrema from the CPU reference Gaussian scale space.

use wgpu::util::DeviceExt;
use wgpu::{Buffer, BufferUsages, CommandEncoder, ComputePipeline, Device, Queue};

const LEVELS: usize = 5;
const GROUP: u32 = 8;
const VRAM_BUDGET: u64 = 64_000_000;

#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("invalid blemish LoG grid or scale factors")]
    InvalidGrid,
    #[error("blemish LoG grid exceeds GPU buffer or dispatch limits")]
    GridTooLarge,
    #[error("blemish LoG readback failed: {0}")]
    Readback(#[from] wgpu::BufferAsyncError),
    #[error("blemish LoG GPU wait failed: {0}")]
    Poll(#[from] wgpu::PollError),
    #[error("blemish LoG mapping failed: {0}")]
    MapRange(#[from] wgpu::MapRangeError),
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LogParams {
    scales: [f32; 4],
    size: [u32; 2],
    last_scale: f32,
    pad: u32,
}

pub struct BlemishLog {
    device: Device,
    queue: Queue,
    laplacian: ComputePipeline,
    extrema: ComputePipeline,
}

impl BlemishLog {
    /// Compile the two passes once per device. The queue must belong to the device.
    #[must_use]
    pub fn new(device: &Device, queue: &Queue) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("R02 blemish LoG"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../../shaders/retouch/blemish_log.wgsl").into(),
            ),
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            device: device.clone(),
            queue: queue.clone(),
            laplacian: pipeline("laplacian"),
            extrema: pipeline("extrema"),
        }
    }

    /// Find positive LoG maxima of one channel. Supply five row-major planes
    /// in increasing sigma order and their signed sigma-squared factors.
    /// Returns row-major indices per scale for CPU contrast and kind measurement.
    /// Run on the detection worker because the readback waits for GPU completion.
    ///
    /// # Errors
    /// Returns an error for invalid or unsupported input geometry or failed readback.
    pub fn extrema(
        &self,
        size: [u32; 2],
        smooth: [&[f32]; LEVELS],
        scales: [f32; LEVELS],
    ) -> Result<[Vec<usize>; LEVELS], LogError> {
        let rows = self.rows_per_dispatch(size, smooth, scales)?;
        let [width, height] = size.map(|n| n as usize);
        let mut peaks: [Vec<usize>; LEVELS] = std::array::from_fn(|_| Vec::new());
        // Two rows of halo cover the Laplacian and the extrema neighborhood.
        let core_rows = if rows >= height { height } else { rows - 4 };
        for start in (0..height).step_by(core_rows) {
            let end = (start + core_rows).min(height);
            let top = start.saturating_sub(2);
            let bottom = (end + 2).min(height);
            let tile = [
                size[0],
                u32::try_from(bottom - top).map_err(|_| LogError::InvalidGrid)?,
            ];
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let (params, responses) = self.encode_laplacian(
                &mut encoder,
                tile,
                smooth.map(|plane| &plane[top * width..bottom * width]),
                scales,
            );
            let masks = self.buffer(4 * pixels(tile), BufferUsages::COPY_SRC);
            self.dispatch(
                &mut encoder,
                &self.extrema,
                [tile[0], tile[1], 1],
                &[(0, &params), (2, &responses), (3, &masks)],
            );
            let masks: Vec<u32> = self.readback(encoder, &masks)?;
            let interior = &masks[(start - top) * width..(end - top) * width];
            for (i, &mask) in interior.iter().enumerate() {
                let mut bits = mask;
                while bits != 0 {
                    peaks[bits.trailing_zeros() as usize].push(start * width + i);
                    bits &= bits - 1;
                }
            }
        }
        Ok(peaks)
    }

    /// Read the five signed LoG response planes of a single dispatch, scale first.
    ///
    /// # Errors
    /// Returns an error for invalid input, a grid that requires tiling, or failed readback.
    pub fn responses(
        &self,
        size: [u32; 2],
        smooth: [&[f32]; LEVELS],
        scales: [f32; LEVELS],
    ) -> Result<Vec<f32>, LogError> {
        if self.rows_per_dispatch(size, smooth, scales)? < size[1] as usize {
            return Err(LogError::GridTooLarge);
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let (_, responses) = self.encode_laplacian(&mut encoder, size, smooth, scales);
        self.readback(encoder, &responses)
    }

    fn rows_per_dispatch(
        &self,
        size: [u32; 2],
        smooth: [&[f32]; LEVELS],
        scales: [f32; LEVELS],
    ) -> Result<usize, LogError> {
        let [w, h] = size;
        if w == 0
            || h == 0
            || smooth
                .iter()
                .any(|plane| plane.len() as u64 != pixels(size))
            || scales.iter().any(|v| !v.is_finite())
        {
            return Err(LogError::InvalidGrid);
        }
        let limits = self.device.limits();
        let groups = limits.max_compute_workgroups_per_dimension;
        let binding_limit = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        let row_bytes = 4 * u64::from(w);
        let rows = (binding_limit / (LEVELS as u64 * row_bytes))
            .min(
                (VRAM_BUDGET - size_of::<LogParams>() as u64)
                    / ((2 * LEVELS as u64 + 1) * row_bytes),
            )
            .min(u64::from(groups) * u64::from(GROUP));
        if w.div_ceil(GROUP) > groups || rows < u64::from(h.min(5)) {
            return Err(LogError::GridTooLarge);
        }
        usize::try_from(rows).map_err(|_| LogError::GridTooLarge)
    }

    fn encode_laplacian(
        &self,
        encoder: &mut CommandEncoder,
        size: [u32; 2],
        smooth: [&[f32]; LEVELS],
        [s0, s1, s2, s3, s4]: [f32; LEVELS],
    ) -> (Buffer, Buffer) {
        let plane_bytes = 4 * pixels(size);
        let stack_bytes = plane_bytes * LEVELS as u64;
        let input = self.buffer(stack_bytes, BufferUsages::COPY_DST);
        let responses = self.buffer(stack_bytes, BufferUsages::COPY_SRC);
        for (k, plane) in smooth.into_iter().enumerate() {
            self.queue
                .write_buffer(&input, k as u64 * plane_bytes, bytemuck::cast_slice(plane));
        }
        let params = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("R02 LoG parameters"),
                contents: bytemuck::bytes_of(&LogParams {
                    scales: [s0, s1, s2, s3],
                    size,
                    last_scale: s4,
                    pad: 0,
                }),
                usage: BufferUsages::UNIFORM,
            });
        self.dispatch(
            encoder,
            &self.laplacian,
            [size[0], size[1], 5],
            &[(0, &params), (1, &input), (2, &responses)],
        );
        (params, responses)
    }

    fn buffer(&self, size: u64, usage: BufferUsages) -> Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("R02 LoG working buffer"),
            size,
            usage: BufferUsages::STORAGE | usage,
            mapped_at_creation: false,
        })
    }

    fn dispatch(
        &self,
        encoder: &mut CommandEncoder,
        pipeline: &ComputePipeline,
        [w, h, levels]: [u32; 3],
        bindings: &[(u32, &Buffer)],
    ) {
        let entries: Vec<_> = bindings
            .iter()
            .map(|&(binding, buffer)| wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(w.div_ceil(GROUP), h.div_ceil(GROUP), levels);
    }

    fn readback<T: bytemuck::Pod>(
        &self,
        mut encoder: CommandEncoder,
        output: &Buffer,
    ) -> Result<Vec<T>, LogError> {
        let download = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("R02 LoG readback"),
            size: output.size(),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(output, 0, &download, 0, output.size());
        let submission = self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        let slice = download.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device.poll(wgpu::PollType::Wait {
            submission_index: submission,
            timeout: None,
        })?;
        rx.recv().map_err(|_| wgpu::BufferAsyncError)??;
        let values = bytemuck::cast_slice(&slice.get_mapped_range()?).to_vec();
        download.unmap();
        Ok(values)
    }
}

fn pixels([w, h]: [u32; 2]) -> u64 {
    u64::from(w) * u64::from(h)
}
