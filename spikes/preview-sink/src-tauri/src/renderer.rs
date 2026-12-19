//! Headless synthetic wgpu renderer: calibrated `rgba16float` GPU load compute pass,
//! deterministic gradient+grid+barcode pattern pass, 3-slot `map_async` readback ring,
//! and simulated device-lost + recovery (SPEC-F02 REQ-F02-02, REQ-F02-03, REQ-F02-10).

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::barcode::BarcodeConfig;

/// Number of staging buffers in the GPU->CPU readback ring (SPEC-F02 T-F02-01).
pub const READBACK_RING_SLOTS: usize = 3;

/// Environment variable that triggers simulated GPU device loss at a specific `gen`.
pub const ENV_DEVICE_LOST_AT: &str = "SPIKE_DEVICE_LOST_AT";
/// Environment variable selecting backend (`auto`, `dx12`, `vulkan`, `gl`).
pub const ENV_WGPU_BACKEND: &str = "SPIKE_WGPU_BACKEND";
/// Environment variable filtering GPU adapter by case-insensitive substring or device type.
pub const ENV_GPU_ADAPTER: &str = "SPIKE_GPU_ADAPTER";

/// Backend selection for `wgpu::Instance`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WgpuBackendChoice {
    /// DX12 on Windows (with PRIMARY fallback), Vulkan on Linux/WSL.
    #[default]
    Auto,
    /// DirectX 12 backend.
    Dx12,
    /// Vulkan backend (hardware GPU, WSL dzn, or lavapipe).
    Vulkan,
    /// OpenGL/GLES backend.
    Gl,
}

impl WgpuBackendChoice {
    /// Parses a backend string (`auto`, `dx12`, `vulkan`, `gl`).
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dx12" | "d3d12" => Self::Dx12,
            "vulkan" | "vk" => Self::Vulkan,
            "gl" | "gles" | "opengl" => Self::Gl,
            _ => Self::Auto,
        }
    }

    /// Reads `SPIKE_WGPU_BACKEND` if set, otherwise returns [`Self::Auto`].
    #[must_use]
    pub fn from_env() -> Self {
        std::env::var(ENV_WGPU_BACKEND).map_or(Self::Auto, |v| Self::parse(&v))
    }

    fn to_wgpu_backends(self) -> wgpu::Backends {
        match self {
            Self::Auto => {
                if cfg!(target_os = "windows") {
                    wgpu::Backends::DX12
                } else {
                    wgpu::Backends::VULKAN
                }
            }
            Self::Dx12 => wgpu::Backends::DX12,
            Self::Vulkan => wgpu::Backends::VULKAN,
            Self::Gl => wgpu::Backends::GL,
        }
    }
}

/// Configuration for [`SyntheticRenderer`].
#[derive(Debug, Clone)]
pub struct RendererConfig {
    /// Output preview width in pixels.
    pub width: u32,
    /// Output preview height in pixels.
    pub height: u32,
    /// Requested wgpu backend.
    pub backend: WgpuBackendChoice,
    /// Optional case-insensitive adapter name or type filter (`discrete`, `integrated`, `cpu`, or substring).
    pub adapter_filter: Option<String>,
    /// Target synthetic GPU compute load in milliseconds (`0.0` disables load pass).
    pub gpu_load_ms: f64,
    /// Number of packed `rgba16float` pixels (8 bytes each) in the GPU load storage buffer.
    pub gpu_load_pixels: u32,
    /// Barcode geometry.
    pub barcode: BarcodeConfig,
    /// Optional `gen` at which to call `device.destroy()` once to test device-lost resilience.
    pub device_lost_at: Option<u32>,
}

impl RendererConfig {
    /// Reads optional `SPIKE_DEVICE_LOST_AT` env var.
    #[must_use]
    pub fn device_lost_at_from_env() -> Option<u32> {
        std::env::var(ENV_DEVICE_LOST_AT)
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
    }

    /// Reads optional `SPIKE_GPU_ADAPTER` env var.
    #[must_use]
    pub fn adapter_filter_from_env() -> Option<String> {
        std::env::var(ENV_GPU_ADAPTER)
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    }
}

/// Serializable GPU adapter and backend metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterSummary {
    /// Adapter marketing name.
    pub name: String,
    /// Active wgpu backend (`dx12`, `vulkan`, `gl`, `metal`, `noop`).
    pub wgpu_backend: String,
    /// Device type (`DiscreteGpu`, `IntegratedGpu`, `Cpu`, `VirtualGpu`, `Other`).
    pub device_type: String,
    /// Driver name reported by the backend.
    pub driver: String,
    /// Driver version/info string.
    pub driver_info: String,
    /// PCI vendor ID.
    pub vendor: u32,
    /// PCI device ID.
    pub device: u32,
}

/// Result of calibrating the synthetic GPU compute load pass.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GpuLoadCalibration {
    /// Requested load duration in milliseconds.
    pub target_ms: f64,
    /// Calibrated inner loop iterations per invocation.
    pub iterations: u32,
    /// Actual buffer size in `rgba16float` pixels (clamped to adapter storage limits).
    pub pixel_count: u32,
    /// Measured median dispatch time in milliseconds at calibrated `iterations`.
    pub measured_ms: f64,
}

/// Errors produced by [`SyntheticRenderer`].
#[derive(Debug, Error)]
pub enum RendererError {
    /// Dimensions are invalid (`width == 0` or `height == 0`).
    #[error("invalid render dimensions: {width}x{height}")]
    InvalidDimensions { width: u32, height: u32 },
    /// No suitable GPU adapter was found for the requested backend/filter.
    #[error("no wgpu adapter available (backend={backend:?}, filter={filter:?})")]
    NoAdapter {
        backend: WgpuBackendChoice,
        filter: Option<String>,
    },
    /// Failed to request logical device/queue from adapter.
    #[error("failed to request wgpu device: {0}")]
    RequestDevice(#[from] wgpu::RequestDeviceError),
    /// GPU device was lost (real or simulated via `SPIKE_DEVICE_LOST_AT`).
    #[error("gpu device lost at gen={frame_gen}: {reason}")]
    DeviceLost { frame_gen: u32, reason: String },
    /// Readback staging buffer mapping failed.
    #[error("readback failed at gen={frame_gen}: {reason}")]
    ReadbackFailed { frame_gen: u32, reason: String },
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PatternParamsUniform {
    width: u32,
    height: u32,
    frame_gen: u32,
    barcode_x: u32,
    barcode_y: u32,
    barcode_cell_px: u32,
    barcode_bits: u32,
    _pad: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct LoadParamsUniform {
    pixel_count: u32,
    iterations: u32,
    frame_gen: u32,
    dispatch_width: u32,
}

struct ReadbackSlot {
    buffer: wgpu::Buffer,
}

struct GpuContext {
    adapter_summary: AdapterSummary,
    device: wgpu::Device,
    queue: wgpu::Queue,
    device_lost_flag: Arc<AtomicBool>,
    uncaptured_error_flag: Arc<AtomicBool>,
    pattern_pipeline: wgpu::ComputePipeline,
    pattern_uniform: wgpu::Buffer,
    pattern_bind_group: wgpu::BindGroup,
    load_pipeline: wgpu::ComputePipeline,
    load_uniform: wgpu::Buffer,
    load_bind_group: wgpu::BindGroup,
    load_pixel_count: u32,
    output_texture: wgpu::Texture,
    padded_bytes_per_row: u32,
    readback_ring: Vec<ReadbackSlot>,
    next_slot: usize,
}

/// Read-only view into one mapped readback slot; unmaps automatically on drop.
pub struct MappedReadbackFrame<'a> {
    /// Slot index (`0..3`).
    pub slot: u8,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Row stride in bytes (aligned to 256 bytes).
    pub stride: u32,
    buffer: &'a wgpu::Buffer,
    view: Option<wgpu::BufferView>,
}

impl MappedReadbackFrame<'_> {
    /// Borrow the mapped RGBA8 byte slice (`stride * height` bytes).
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.view.as_deref().unwrap_or(&[])
    }
}

impl Drop for MappedReadbackFrame<'_> {
    fn drop(&mut self) {
        drop(self.view.take());
        self.buffer.unmap();
    }
}

/// Aligns `bytes` up to `wgpu::COPY_BYTES_PER_ROW_ALIGNMENT` (256 bytes).
#[must_use]
pub const fn align_bytes_per_row(unpadded_bytes_per_row: u32) -> u32 {
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let rem = unpadded_bytes_per_row % align;
    if rem == 0 {
        unpadded_bytes_per_row
    } else {
        unpadded_bytes_per_row + (align - rem)
    }
}

fn backend_name(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::Dx12 => "dx12",
        wgpu::Backend::Vulkan => "vulkan",
        wgpu::Backend::Gl => "gl",
        wgpu::Backend::Metal => "metal",
        wgpu::Backend::BrowserWebGpu => "webgpu",
        wgpu::Backend::Noop => "noop",
    }
}

fn select_adapter(
    instance: &wgpu::Instance,
    choice: WgpuBackendChoice,
    filter: Option<&str>,
) -> Option<wgpu::Adapter> {
    let primary_backends = choice.to_wgpu_backends();
    let mut adapters = futures_executor::block_on(instance.enumerate_adapters(primary_backends));
    if adapters.is_empty() && choice == WgpuBackendChoice::Auto {
        adapters = futures_executor::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
    }
    if adapters.is_empty() {
        return None;
    }

    if let Some(raw_filter) = filter {
        let needle = raw_filter.trim().to_ascii_lowercase();
        if let Some(found) = adapters.iter().position(|a| {
            let info = a.get_info();
            match needle.as_str() {
                "discrete" | "dgpu" => info.device_type == wgpu::DeviceType::DiscreteGpu,
                "integrated" | "igpu" => info.device_type == wgpu::DeviceType::IntegratedGpu,
                "cpu" | "lavapipe" | "llvmpipe" => {
                    info.device_type == wgpu::DeviceType::Cpu
                        || info.name.to_ascii_lowercase().contains("llvmpipe")
                }
                other => info.name.to_ascii_lowercase().contains(other),
            }
        }) {
            return Some(adapters.swap_remove(found));
        }
    }

    // Default preference: DiscreteGpu > IntegratedGpu > VirtualGpu > Cpu > Other.
    adapters.sort_by_key(|a| match a.get_info().device_type {
        wgpu::DeviceType::DiscreteGpu => 0_u8,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Cpu => 3,
        wgpu::DeviceType::Other => 4,
    });
    adapters.into_iter().next()
}

fn create_pattern_resources(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (
    wgpu::ComputePipeline,
    wgpu::Buffer,
    wgpu::Texture,
    wgpu::BindGroup,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("pattern-shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("shaders/pattern.wgsl"))),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("pattern-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
                count: None,
            },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("pattern-pl"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("pattern-pipeline"),
        layout: Some(&layout),
        module: &shader,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("pattern-uniform"),
        size: u64::try_from(std::mem::size_of::<PatternParamsUniform>()).unwrap_or(32),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("preview-output-rgba8"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("pattern-bg"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
        ],
    });
    (pipeline, uniform, texture, bind_group)
}

fn create_load_resources(
    device: &wgpu::Device,
    requested_pixels: u32,
    max_storage_bytes: u64,
) -> (wgpu::ComputePipeline, wgpu::Buffer, wgpu::BindGroup, u32) {
    let max_binding_pixels =
        u32::try_from((max_storage_bytes / 8).min(u64::from(u32::MAX))).unwrap_or(1_048_576);
    let pixel_count = requested_pixels.clamp(256, max_binding_pixels);
    let storage = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu-load-rgba16f"),
        size: u64::from(pixel_count) * 8,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu-load-uniform"),
        size: u64::try_from(std::mem::size_of::<LoadParamsUniform>()).unwrap_or(16),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("gpu-load-shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("shaders/gpu_load.wgsl"))),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("gpu-load-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("gpu-load-pl"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("gpu-load-pipeline"),
        layout: Some(&layout),
        module: &shader,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gpu-load-bg"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: storage.as_entire_binding(),
            },
        ],
    });
    (pipeline, uniform, bind_group, pixel_count)
}

fn create_context(cfg: &RendererConfig) -> Result<GpuContext, RendererError> {
    if cfg.width == 0 || cfg.height == 0 {
        return Err(RendererError::InvalidDimensions {
            width: cfg.width,
            height: cfg.height,
        });
    }

    let instance_desc = wgpu::InstanceDescriptor {
        backends: if cfg.backend == WgpuBackendChoice::Auto {
            wgpu::Backends::PRIMARY
        } else {
            cfg.backend.to_wgpu_backends()
        },
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    };
    let instance = wgpu::Instance::new(instance_desc);

    let adapter = select_adapter(&instance, cfg.backend, cfg.adapter_filter.as_deref())
        .ok_or_else(|| RendererError::NoAdapter {
            backend: cfg.backend,
            filter: cfg.adapter_filter.clone(),
        })?;

    let info = adapter.get_info();
    let adapter_summary = AdapterSummary {
        name: info.name,
        wgpu_backend: backend_name(info.backend).to_owned(),
        device_type: format!("{:?}", info.device_type),
        driver: info.driver,
        driver_info: info.driver_info,
        vendor: info.vendor,
        device: info.device,
    };

    let adapter_limits = adapter.limits();
    let device_desc = wgpu::DeviceDescriptor {
        label: Some("spike-preview-sink-device"),
        required_features: wgpu::Features::empty(),
        required_limits: adapter_limits.clone(),
        memory_hints: wgpu::MemoryHints::Performance,
        ..wgpu::DeviceDescriptor::default()
    };
    let (device, queue) = futures_executor::block_on(adapter.request_device(&device_desc))?;

    let device_lost_flag = Arc::new(AtomicBool::new(false));
    let lost_clone = Arc::clone(&device_lost_flag);
    device.set_device_lost_callback(move |reason, message| {
        lost_clone.store(true, Ordering::SeqCst);
        tracing::warn!(
            event = "wgpu_device_lost_callback",
            ?reason,
            message = %message,
            "wgpu device lost callback triggered"
        );
    });

    let uncaptured_error_flag = Arc::new(AtomicBool::new(false));
    let err_clone = Arc::clone(&uncaptured_error_flag);
    device.on_uncaptured_error(Arc::new(move |err| {
        err_clone.store(true, Ordering::SeqCst);
        tracing::error!(
            event = "wgpu_uncaptured_error",
            error = %err,
            "wgpu uncaptured error"
        );
    }));

    let (pattern_pipeline, pattern_uniform, output_texture, pattern_bind_group) =
        create_pattern_resources(&device, cfg.width, cfg.height);
    let (load_pipeline, load_uniform, load_bind_group, load_pixel_count) = create_load_resources(
        &device,
        cfg.gpu_load_pixels,
        adapter_limits.max_storage_buffer_binding_size,
    );

    let padded_bytes_per_row = align_bytes_per_row(cfg.width.saturating_mul(4));
    let staging_size = u64::from(padded_bytes_per_row) * u64::from(cfg.height);
    let mut readback_ring = Vec::with_capacity(READBACK_RING_SLOTS);
    for slot_idx in 0..READBACK_RING_SLOTS {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&format!("readback-slot-{slot_idx}")),
            size: staging_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        readback_ring.push(ReadbackSlot { buffer });
    }

    Ok(GpuContext {
        adapter_summary,
        device,
        queue,
        device_lost_flag,
        uncaptured_error_flag,
        pattern_pipeline,
        pattern_uniform,
        pattern_bind_group,
        load_pipeline,
        load_uniform,
        load_bind_group,
        load_pixel_count,
        output_texture,
        padded_bytes_per_row,
        readback_ring,
        next_slot: 0,
    })
}

/// Synthetic wgpu preview renderer with calibrated GPU load, 3-slot readback ring,
/// and simulated device-lost recovery.
pub struct SyntheticRenderer {
    cfg: RendererConfig,
    ctx: GpuContext,
    calibration: GpuLoadCalibration,
    device_lost_triggered: bool,
}

impl SyntheticRenderer {
    /// Initializes wgpu context, creates pipelines and 3-slot readback ring, and calibrates
    /// synthetic GPU compute load for `cfg.gpu_load_ms`.
    ///
    /// # Errors
    /// Returns [`RendererError`] if adapter/device initialization or calibration fails.
    pub fn new(cfg: RendererConfig) -> Result<Self, RendererError> {
        let ctx = create_context(&cfg)?;
        let mut renderer = Self {
            calibration: GpuLoadCalibration {
                target_ms: cfg.gpu_load_ms,
                iterations: 0,
                pixel_count: ctx.load_pixel_count,
                measured_ms: 0.0,
            },
            cfg,
            ctx,
            device_lost_triggered: false,
        };
        renderer.calibration = renderer.calibrate_gpu_load()?;
        Ok(renderer)
    }

    /// Active GPU adapter and backend metadata.
    #[must_use]
    pub fn adapter_summary(&self) -> &AdapterSummary {
        &self.ctx.adapter_summary
    }

    /// Calibrated synthetic GPU load parameters.
    #[must_use]
    pub const fn calibration(&self) -> GpuLoadCalibration {
        self.calibration
    }

    /// Current output dimensions `(width, height)`.
    #[must_use]
    pub const fn dimensions(&self) -> (u32, u32) {
        (self.cfg.width, self.cfg.height)
    }

    /// Resizes output texture and 3-slot readback ring.
    ///
    /// # Errors
    /// Returns [`RendererError`] if new dimensions are zero or GPU re-creation fails.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RendererError> {
        if width == 0 || height == 0 {
            return Err(RendererError::InvalidDimensions { width, height });
        }
        if width == self.cfg.width && height == self.cfg.height {
            return Ok(());
        }
        self.cfg.width = width;
        self.cfg.height = height;
        self.ctx = create_context(&self.cfg)?;
        Ok(())
    }

    /// Recreates the wgpu context after a real or simulated device loss.
    ///
    /// # Errors
    /// Returns [`RendererError`] if adapter/device recovery fails.
    pub fn recover(&mut self) -> Result<(), RendererError> {
        tracing::info!(event = "gpu_recover_start", "Recovering wgpu context");
        self.ctx = create_context(&self.cfg)?;
        tracing::info!(
            event = "gpu_recover_done",
            adapter = %self.ctx.adapter_summary.name,
            backend = %self.ctx.adapter_summary.wgpu_backend,
            "Recovered wgpu context"
        );
        Ok(())
    }

    fn dispatch_gpu_load_once(
        &self,
        iterations: u32,
        frame_gen: u32,
    ) -> Result<f64, RendererError> {
        const WG_SIZE: u32 = 256;
        const MAX_WG_X: u32 = 4096;

        let total_wg = self.ctx.load_pixel_count.div_ceil(WG_SIZE);
        let wg_x = total_wg.clamp(1, MAX_WG_X);
        let wg_y = total_wg.div_ceil(wg_x).max(1);
        let dispatch_width = wg_x.saturating_mul(WG_SIZE);

        let params = LoadParamsUniform {
            pixel_count: self.ctx.load_pixel_count,
            iterations,
            frame_gen,
            dispatch_width,
        };
        self.ctx
            .queue
            .write_buffer(&self.ctx.load_uniform, 0, bytemuck::bytes_of(&params));

        let t0 = Instant::now();
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("gpu-load-encoder"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("gpu-load-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.ctx.load_pipeline);
            pass.set_bind_group(0, &self.ctx.load_bind_group, &[]);
            pass.dispatch_workgroups(wg_x, wg_y, 1);
        }
        self.ctx.queue.submit([encoder.finish()]);
        self.ctx
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RendererError::DeviceLost {
                frame_gen,
                reason: e.to_string(),
            })?;
        Ok(t0.elapsed().as_secs_f64() * 1000.0)
    }

    fn calibrate_gpu_load(&self) -> Result<GpuLoadCalibration, RendererError> {
        let target_ms = self.cfg.gpu_load_ms;
        if target_ms <= 0.0 {
            return Ok(GpuLoadCalibration {
                target_ms: 0.0,
                iterations: 0,
                pixel_count: self.ctx.load_pixel_count,
                measured_ms: 0.0,
            });
        }

        // Warm-up dispatch (shader JIT / clock boost).
        let _ = self.dispatch_gpu_load_once(1, 0)?;

        let mut iters = 1_u32;
        let mut probe_ms = self.dispatch_gpu_load_once(iters, 0)?;
        while probe_ms < target_ms * 0.5 && iters < 4096 {
            iters = iters.saturating_mul(2);
            probe_ms = self.dispatch_gpu_load_once(iters, 0)?;
            if probe_ms >= target_ms * 1.5 {
                break;
            }
        }

        // Take median of 3 runs at `iters` and scale linearly to `target_ms`.
        let mut samples = [0.0_f64; 3];
        for s in &mut samples {
            *s = self.dispatch_gpu_load_once(iters, 0)?;
        }
        samples.sort_by(f64::total_cmp);
        let median_ms = samples[1].max(0.005);

        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let calibrated_iters =
            ((f64::from(iters) * (target_ms / median_ms)).round() as u32).clamp(1, 16_384);

        let mut verify = [0.0_f64; 3];
        for s in &mut verify {
            *s = self.dispatch_gpu_load_once(calibrated_iters, 0)?;
        }
        verify.sort_by(f64::total_cmp);

        let cal = GpuLoadCalibration {
            target_ms,
            iterations: calibrated_iters,
            pixel_count: self.ctx.load_pixel_count,
            measured_ms: verify[1],
        };
        tracing::info!(
            event = "gpu_load_calibrated",
            target_ms = cal.target_ms,
            iterations = cal.iterations,
            pixel_count = cal.pixel_count,
            measured_ms = cal.measured_ms,
            "Calibrated synthetic GPU load"
        );
        Ok(cal)
    }

    fn render_to_texture(&self, frame_gen: u32) -> Result<(), RendererError> {
        let width = self.cfg.width;
        let height = self.cfg.height;
        let _render_span = tracing::info_span!(
            "render",
            gen = frame_gen,
            width = width,
            height = height
        )
        .entered();

        if self.calibration.iterations > 0 {
            let _load_span = tracing::info_span!(
                "gpu_load",
                gen = frame_gen,
                width = width,
                height = height
            )
            .entered();
            let _ = self.dispatch_gpu_load_once(self.calibration.iterations, frame_gen)?;
        }

        let pattern_params = PatternParamsUniform {
            width,
            height,
            frame_gen,
            barcode_x: self.cfg.barcode.x,
            barcode_y: self.cfg.barcode.y,
            barcode_cell_px: self.cfg.barcode.cell_px,
            barcode_bits: self.cfg.barcode.bits,
            _pad: 0,
        };
        self.ctx.queue.write_buffer(
            &self.ctx.pattern_uniform,
            0,
            bytemuck::bytes_of(&pattern_params),
        );

        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pattern-render-encoder"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("pattern-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.ctx.pattern_pipeline);
            pass.set_bind_group(0, &self.ctx.pattern_bind_group, &[]);
            pass.dispatch_workgroups(width.div_ceil(16), height.div_ceil(16), 1);
        }
        self.ctx.queue.submit([encoder.finish()]);
        if let Err(err) = self.ctx.device.poll(wgpu::PollType::wait_indefinitely()) {
            return Err(RendererError::DeviceLost {
                frame_gen,
                reason: err.to_string(),
            });
        }
        if self.ctx.device_lost_flag.load(Ordering::SeqCst)
            || self.ctx.uncaptured_error_flag.swap(false, Ordering::SeqCst)
        {
            return Err(RendererError::DeviceLost {
                frame_gen,
                reason: "device lost or uncaptured error during render".to_owned(),
            });
        }
        Ok(())
    }

    fn enqueue_texture_copy(&self, staging_buffer: &wgpu::Buffer) {
        let mut copy_encoder =
            self.ctx
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("readback-copy-encoder"),
                });
        copy_encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.ctx.output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: staging_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.ctx.padded_bytes_per_row),
                    rows_per_image: Some(self.cfg.height),
                },
            },
            wgpu::Extent3d {
                width: self.cfg.width,
                height: self.cfg.height,
                depth_or_array_layers: 1,
            },
        );
        self.ctx.queue.submit([copy_encoder.finish()]);
    }

    fn readback_slot(&mut self, frame_gen: u32) -> Result<MappedReadbackFrame<'_>, RendererError> {
        let width = self.cfg.width;
        let height = self.cfg.height;
        let slot_idx = self.ctx.next_slot;
        self.ctx.next_slot = (self.ctx.next_slot + 1) % self.ctx.readback_ring.len();
        let slot_u8 = u8::try_from(slot_idx).unwrap_or(0);
        let stride = self.ctx.padded_bytes_per_row;

        let _readback_span = tracing::info_span!(
            "readback",
            gen = frame_gen,
            slot = slot_u8,
            width = width,
            height = height
        )
        .entered();

        let staging_buffer = &self.ctx.readback_ring[slot_idx].buffer;
        self.enqueue_texture_copy(staging_buffer);

        let slice = staging_buffer.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });

        if let Err(err) = self.ctx.device.poll(wgpu::PollType::wait_indefinitely()) {
            return Err(RendererError::DeviceLost {
                frame_gen,
                reason: err.to_string(),
            });
        }

        match rx.try_recv() {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                return Err(if self.ctx.device_lost_flag.load(Ordering::SeqCst) {
                    RendererError::DeviceLost {
                        frame_gen,
                        reason: err.to_string(),
                    }
                } else {
                    RendererError::ReadbackFailed {
                        frame_gen,
                        reason: err.to_string(),
                    }
                });
            }
            Err(_) => {
                return Err(RendererError::DeviceLost {
                    frame_gen,
                    reason: "map_async callback did not complete after poll".to_owned(),
                });
            }
        }

        if self.ctx.device_lost_flag.load(Ordering::SeqCst)
            || self.ctx.uncaptured_error_flag.swap(false, Ordering::SeqCst)
        {
            staging_buffer.unmap();
            return Err(RendererError::DeviceLost {
                frame_gen,
                reason: "device lost or uncaptured error during readback".to_owned(),
            });
        }

        let view = match slice.get_mapped_range() {
            Ok(v) => v,
            Err(err) => {
                staging_buffer.unmap();
                return Err(RendererError::ReadbackFailed {
                    frame_gen,
                    reason: err.to_string(),
                });
            }
        };
        Ok(MappedReadbackFrame {
            slot: slot_u8,
            width,
            height,
            stride,
            buffer: staging_buffer,
            view: Some(view),
        })
    }

    /// Renders one frame for `frame_gen` (synthetic GPU load + deterministic pattern with barcode)
    /// and reads pixels back through the 3-slot `map_async` staging ring.
    ///
    /// Emits `render`, `gpu_load`, and `readback` `tracing` spans.
    ///
    /// # Errors
    /// Returns [`RendererError::DeviceLost`] or [`RendererError::ReadbackFailed`] without panicking.
    pub fn render_and_readback(
        &mut self,
        frame_gen: u32,
    ) -> Result<MappedReadbackFrame<'_>, RendererError> {
        if !self.device_lost_triggered && self.cfg.device_lost_at == Some(frame_gen) {
            self.device_lost_triggered = true;
            tracing::warn!(
                event = "device_lost_simulated",
                gen = frame_gen,
                "Simulating GPU device loss via device.destroy()"
            );
            self.ctx.device_lost_flag.store(true, Ordering::SeqCst);
            self.ctx.device.destroy();
        }
        self.render_to_texture(frame_gen)?;
        self.readback_slot(frame_gen)
    }
}
