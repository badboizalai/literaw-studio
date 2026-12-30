//! SPEC-R01 masked Gaussian, D&B preparation and tiled skin recombination.
//!
//! Buffers are row-major and belong to one device. The caller supplies nonempty
//! regions, alpha and its face-limited convolution support, and schedules the
//! canonical ROI statistics between preparation dispatches.

use wgpu::util::DeviceExt;
use wgpu::{Buffer, CommandEncoder, ComputePipeline, Device};

const GAUSS_WGSL: &str = include_str!("../../shaders/retouch/ng_gauss.wgsl");
const DNB_WGSL: &str = include_str!("../../shaders/retouch/dnb.wgsl");
pub const SKIN_SMOOTH_WGSL: &str = concat!(
    include_str!("../../shaders/color/oklab.wgsl"),
    include_str!("../../shaders/retouch/skin_smooth.wgsl"),
);
const GROUP: u32 = 8;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinMode {
    Highpass = 0,
    Freqsep = 1,
    NeutralGray = 2,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinSmoothUniforms {
    pub s: f32,
    pub g_p: f32,
    pub w_low: f32,
    pub w_high: f32,
    pub g_dnb: f32,
    pub sigma_t: f32,
    pub sigma_m: f32,
    pub sigma_d: f32,
    pub opacity: f32,
    pub roi_scale: f32,
    pub mode: u32,
    pub pad: [u32; 5],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinTile {
    /// Input extent including halo, clipped at image edges.
    pub size: [u32; 2],
    /// First output pixel relative to the padded input's top-left.
    pub offset: [u32; 2],
    pub output_size: [u32; 2],
    pub coarse_size: [u32; 2],
    /// Pixel-center coordinate in the canonical grid of input pixel (0, 0).
    pub coarse_origin: [f32; 2],
}

#[derive(Clone, Copy)]
pub struct SkinInputs<'a> {
    /// Linear Rec.2020 RGBA f32 with halo.
    pub rgba: &'a Buffer,
    /// Layer mask alpha f32 with halo, before opacity.
    pub alpha: &'a Buffer,
    /// B0 numerator/denominator f32 pairs with halo.
    pub fine: &'a Buffer,
    /// Packed B1/B2/R/H_s in canonical ROI coordinates.
    pub coarse: &'a Buffer,
}

#[derive(Clone, Copy)]
pub struct SkinPlane<'a> {
    pub values: &'a Buffer,
    pub support: &'a Buffer,
    pub size: [u32; 2],
}

#[derive(Clone, Copy)]
pub enum GaussianKind {
    /// Finite B0 with halo of at least ceil(3σ).
    Fine,
    /// Canonical blur with centered decimation when σ permits it.
    Coarse,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Blur {
    size: [u32; 2],
    grid: [u32; 2],
    stride: u32,
    radius: u32,
    center: f32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Dnb {
    size: [u32; 2],
    factor: f32,
    sigma: f32,
}

pub struct SkinPass {
    reduce: ComputePipeline,
    horizontal: ComputePipeline,
    vertical: ComputePipeline,
    expand: ComputePipeline,
    residual: ComputePipeline,
    effective: ComputePipeline,
    correction: ComputePipeline,
    luminance: ComputePipeline,
    pack_coarse: ComputePipeline,
    recombine: ComputePipeline,
}

impl SkinPass {
    #[must_use]
    pub fn new(device: &Device) -> Self {
        let shader = |source: &'static str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("R01 skin smoothing"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let gauss = shader(GAUSS_WGSL);
        let dnb = shader(DNB_WGSL);
        let skin = shader(SKIN_SMOOTH_WGSL);
        let pipeline = |module, entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            reduce: pipeline(&gauss, "reduce"),
            horizontal: pipeline(&gauss, "horizontal"),
            vertical: pipeline(&gauss, "vertical"),
            expand: pipeline(&gauss, "expand"),
            residual: pipeline(&dnb, "dnb_residual"),
            effective: pipeline(&dnb, "dnb_effective"),
            correction: pipeline(&dnb, "dnb_correction"),
            luminance: pipeline(&skin, "luminance"),
            pack_coarse: pipeline(&skin, "pack_coarse"),
            recombine: pipeline(&skin, "recombine"),
        }
    }

    /// Extract Oklab L from a linear Rec.2020 RGBA f32 buffer.
    #[must_use]
    pub fn luminance(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        rgba: &Buffer,
        size: [u32; 2],
    ) -> Buffer {
        let output = plane_buffer(device, size, 4);
        let tile = uniform(
            device,
            &SkinTile {
                size,
                ..bytemuck::Zeroable::zeroed()
            },
        );
        dispatch(
            device,
            encoder,
            &self.luminance,
            size,
            &[(0, &tile), (2, rgba), (7, &output)],
        );
        output
    }

    /// Blur (value − center) × support and support in one pair. Use center=0
    /// for ordinary planes and center=mean(H) for the final D&B blur.
    /// `sigma` is the nonnegative radius scale in pixels at the input level.
    #[must_use]
    pub fn gaussian(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        plane: SkinPlane<'_>,
        sigma: f32,
        kind: GaussianKind,
        center: f32,
    ) -> Buffer {
        let size = plane.size;
        let (stride, radius, taps) = gaussian_weights(sigma, kind);
        let grid = size.map(|n| (n - 1).div_ceil(stride) + 1);
        let params = uniform(
            device,
            &Blur {
                size,
                grid,
                stride,
                radius,
                center,
                pad: 0,
            },
        );
        let weights = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("R01 Gaussian weights"),
            contents: bytemuck::cast_slice(&taps),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let vertical = plane_buffer(device, grid, 8);
        let horizontal = plane_buffer(device, grid, 8);
        // Reuse the pack target for the vertical pass after the horizontal pass has read it.
        dispatch(
            device,
            encoder,
            &self.reduce,
            grid,
            &[
                (0, &params),
                (1, plane.values),
                (2, plane.support),
                (5, &vertical),
            ],
        );
        for (pipeline, input, output) in [
            (&self.horizontal, &vertical, &horizontal),
            (&self.vertical, &horizontal, &vertical),
        ] {
            dispatch(
                device,
                encoder,
                pipeline,
                grid,
                &[(0, &params), (3, input), (4, &weights), (5, output)],
            );
        }
        if stride == 1 {
            vertical
        } else {
            let output = plane_buffer(device, size, 8);
            dispatch(
                device,
                encoder,
                &self.expand,
                size,
                &[(0, &params), (3, &vertical), (5, &output)],
            );
            output
        }
    }

    /// Compute D = B0 − R. Blur D at 2σ_R before applying contour protection.
    #[must_use]
    pub fn dnb_residual(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        size: [u32; 2],
        b0: &Buffer,
        reference: &Buffer,
    ) -> Buffer {
        let output = plane_buffer(device, size, 4);
        let params = uniform(
            device,
            &Dnb {
                size,
                factor: 0.0,
                sigma: 0.0,
            },
        );
        dispatch(
            device,
            encoder,
            &self.residual,
            size,
            &[(0, &params), (1, b0), (2, reference), (4, &output)],
        );
        output
    }

    /// Compute D_eff = D − contour × NG(D). When contour is zero, use D directly.
    #[must_use]
    pub fn dnb_effective(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        size: [u32; 2],
        residual: &Buffer,
        blurred: &Buffer,
        contour: f32,
    ) -> Buffer {
        let output = plane_buffer(device, size, 4);
        let params = uniform(
            device,
            &Dnb {
                size,
                factor: contour,
                sigma: 0.0,
            },
        );
        dispatch(
            device,
            encoder,
            &self.effective,
            size,
            &[(0, &params), (2, blurred), (3, residual), (4, &output)],
        );
        output
    }

    /// Compute raw H from D_eff and its canonical MAD. Before recombination,
    /// blur H using its alpha-weighted mean as center and σ = 0.004 × face width.
    #[must_use]
    pub fn dnb_correction(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        size: [u32; 2],
        effective: &Buffer,
        sigma_d: f32,
        burn: f32,
    ) -> Buffer {
        let output = plane_buffer(device, size, 4);
        let params = uniform(
            device,
            &Dnb {
                size,
                factor: burn,
                sigma: sigma_d,
            },
        );
        dispatch(
            device,
            encoder,
            &self.correction,
            size,
            &[(0, &params), (3, effective), (4, &output)],
        );
        output
    }

    /// Pack B1/B2/R/H_s in two words per canonical ROI pixel.
    #[must_use]
    pub fn pack_coarse(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        size: [u32; 2],
        [b1, b2, reference, hs]: [&Buffer; 4],
    ) -> Buffer {
        let output = plane_buffer(device, size, 8);
        let tile = uniform(
            device,
            &SkinTile {
                size,
                ..bytemuck::Zeroable::zeroed()
            },
        );
        dispatch(
            device,
            encoder,
            &self.pack_coarse,
            size,
            &[
                (0, &tile),
                (8, b1),
                (9, b2),
                (10, reference),
                (11, hs),
                (12, &output),
            ],
        );
        output
    }

    /// Combine one tile into unpadded linear Rec.2020 RGBA f32. Both the source
    /// region and its B0 must include the same halo. Zero masked delta copies RGBA.
    #[must_use]
    pub fn recombine(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        tile: SkinTile,
        input: SkinInputs<'_>,
        params: SkinSmoothUniforms,
    ) -> Buffer {
        let output = plane_buffer(device, tile.output_size, 16);
        let size = tile.output_size;
        let tile = uniform(device, &tile);
        let params = uniform(device, &params);
        dispatch(
            device,
            encoder,
            &self.recombine,
            size,
            &[
                (0, &tile),
                (1, &params),
                (2, input.rgba),
                (3, input.alpha),
                (4, input.fine),
                (5, input.coarse),
                (6, &output),
            ],
        );
        output
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn gaussian_weights(sigma: f32, kind: GaussianKind) -> (u32, u32, Vec<f32>) {
    let sigma = f64::from(sigma);
    // Decimate only while σ remains at least eight pixels on the coarse grid.
    // The maximum stride covers the tested σ = 200 px with room to spare.
    let mut stride = 1;
    if let GaussianKind::Coarse = kind {
        while stride < 16 && sigma >= 16.0 * f64::from(stride) {
            stride *= 2;
        }
    }
    // Subtract the average variance of the downsampling tent and linear reconstruction.
    let step = f64::from(stride);
    let sigma_grid = (sigma * sigma - (step * step - 1.0) / 3.0).sqrt() / step;
    let extent = match kind {
        GaussianKind::Coarse if sigma > 4.0 => 4.5,
        _ => 3.0,
    };
    let radius = (extent * sigma_grid).ceil() as u32;
    let weights: Vec<_> = std::iter::once(1.0)
        .chain((1..=radius).map(|i| (-0.5 * (f64::from(i) / sigma_grid).powi(2)).exp()))
        .collect();
    let sum = 2.0 * weights.iter().sum::<f64>() - 1.0;
    (
        stride,
        radius,
        weights.into_iter().map(|w| (w / sum) as f32).collect(),
    )
}

fn uniform<T: bytemuck::Pod>(device: &Device, data: &T) -> Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("R01 uniforms"),
        contents: bytemuck::bytes_of(data),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

fn plane_buffer(device: &Device, [width, height]: [u32; 2], bytes_per_pixel: u64) -> Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("R01 plane"),
        size: u64::from(width) * u64::from(height) * bytes_per_pixel,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

fn dispatch(
    device: &Device,
    encoder: &mut CommandEncoder,
    pipeline: &ComputePipeline,
    [w, h]: [u32; 2],
    bindings: &[(u32, &Buffer)],
) {
    let entries: Vec<_> = bindings
        .iter()
        .map(|&(binding, buffer)| wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        })
        .collect();
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.dispatch_workgroups(w.div_ceil(GROUP), h.div_ceil(GROUP), 1);
}
