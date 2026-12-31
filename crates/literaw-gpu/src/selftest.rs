//! Onboarding GPU self-test (SPEC-U07 T-U07-02, REQ-U07-09, REQ-U07-10).
//!
//! Runs a 1 MP (1024×1024) × 3-pass compute workload (blur + 3D LUT + tone) on a temporary
//! device created from the adapter selected by `settings.gpu`, checks a 5 s deadline between
//! passes, and reuses [`crate::adapters::classify_tier`] for the NFR-025 tier.

use crate::adapters::{Api, BLOCKLIST, Kind, Tier, WARP_ID, classify_tier};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use wgpu::util::DeviceExt;

/// Self-test image width (1024 × 1024 = 1 MP).
pub const SELFTEST_WIDTH: u32 = 1024;
/// Self-test image height (1024 × 1024 = 1 MP).
pub const SELFTEST_HEIGHT: u32 = 1024;
/// Default hard timeout checked before and between compute passes (REQ-U07-10).
pub const DEFAULT_DEADLINE: Duration = Duration::from_secs(5);
/// Maximum adapter name length accepted by `onboarding-state.schema.json`.
pub const MAX_ADAPTER_NAME_CHARS: usize = 128;

const WG: u32 = 16;
const LUT_SIZE: u32 = 17;
const VENDOR_MICROSOFT: u32 = 0x1414;

/// 3-pass compute shader: 5×5 Gaussian blur -> 17³ trilinear 3D LUT -> filmic tone + sRGB.
pub const SELFTEST_WGSL: &str = r"
@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var dst_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var lut_tex: texture_3d<f32>;

@compute @workgroup_size(16, 16, 1)
fn pass_blur(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(src_tex);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let w = array<f32, 5>(1.0, 4.0, 6.0, 4.0, 1.0);
    let max_x = i32(dims.x) - 1;
    let max_y = i32(dims.y) - 1;
    let cx = i32(gid.x);
    let cy = i32(gid.y);
    var acc = vec3<f32>(0.0);
    for (var dy: i32 = -2; dy <= 2; dy = dy + 1) {
        let wy = w[dy + 2];
        let sy = clamp(cy + dy, 0, max_y);
        for (var dx: i32 = -2; dx <= 2; dx = dx + 1) {
            let sx = clamp(cx + dx, 0, max_x);
            let px = textureLoad(src_tex, vec2<i32>(sx, sy), 0).rgb;
            acc = acc + px * (wy * w[dx + 2]);
        }
    }
    textureStore(dst_tex, vec2<i32>(cx, cy), vec4<f32>(acc * (1.0 / 256.0), 1.0));
}

fn lut_fetch(i: vec3<i32>) -> vec3<f32> {
    return textureLoad(lut_tex, i, 0).rgb;
}

@compute @workgroup_size(16, 16, 1)
fn pass_lut(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(src_tex);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let coord = vec2<i32>(i32(gid.x), i32(gid.y));
    let rgb = clamp(textureLoad(src_tex, coord, 0).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let n_u = textureDimensions(lut_tex);
    let max_idx = vec3<i32>(i32(n_u.x) - 1, i32(n_u.y) - 1, i32(n_u.z) - 1);
    let scaled = rgb * vec3<f32>(f32(max_idx.x), f32(max_idx.y), f32(max_idx.z));
    let i0 = vec3<i32>(floor(scaled));
    let i1 = min(i0 + vec3<i32>(1), max_idx);
    let f = scaled - vec3<f32>(i0);

    let c000 = lut_fetch(vec3<i32>(i0.x, i0.y, i0.z));
    let c100 = lut_fetch(vec3<i32>(i1.x, i0.y, i0.z));
    let c010 = lut_fetch(vec3<i32>(i0.x, i1.y, i0.z));
    let c110 = lut_fetch(vec3<i32>(i1.x, i1.y, i0.z));
    let c001 = lut_fetch(vec3<i32>(i0.x, i0.y, i1.z));
    let c101 = lut_fetch(vec3<i32>(i1.x, i0.y, i1.z));
    let c011 = lut_fetch(vec3<i32>(i0.x, i1.y, i1.z));
    let c111 = lut_fetch(vec3<i32>(i1.x, i1.y, i1.z));

    let c00 = mix(c000, c100, f.x);
    let c10 = mix(c010, c110, f.x);
    let c01 = mix(c001, c101, f.x);
    let c11 = mix(c011, c111, f.x);
    let c0 = mix(c00, c10, f.y);
    let c1 = mix(c01, c11, f.y);
    let out_rgb = mix(c0, c1, f.z);

    textureStore(dst_tex, coord, vec4<f32>(out_rgb, 1.0));
}

fn srgb_oetf(v: f32) -> f32 {
    let c = clamp(v, 0.0, 1.0);
    if (c <= 0.0031308) {
        return c * 12.92;
    }
    return 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}

@compute @workgroup_size(16, 16, 1)
fn pass_tone(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(src_tex);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let coord = vec2<i32>(i32(gid.x), i32(gid.y));
    let x = max(textureLoad(src_tex, coord, 0).rgb * 1.15, vec3<f32>(0.0));
    let mapped = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let luma = dot(mapped, vec3<f32>(0.2126, 0.7152, 0.0722));
    let sat = mix(vec3<f32>(luma), mapped, 1.08);
    let encoded = vec3<f32>(srgb_oetf(sat.r), srgb_oetf(sat.g), srgb_oetf(sat.b));
    textureStore(dst_tex, coord, vec4<f32>(encoded, 1.0));
}
";

/// Errors returned by [`run_selftest`] (mapped to IPC `E_GPU_UNAVAILABLE`, `E_GPU_DEVICE_LOST`,
/// and `E_TIMEOUT`).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SelftestError {
    #[error("no suitable GPU adapter available")]
    GpuUnavailable,
    #[error("GPU device lost during self-test")]
    DeviceLost,
    #[error("GPU self-test exceeded deadline")]
    Timeout,
}

/// Configuration for [`run_selftest`], derived from `settings.gpu`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelftestConfig {
    /// `"auto"`, `"warp"`, or `"<vendor hex4>:<device hex4>:<n>"`.
    pub adapter: String,
    /// Preferred backend (`Dx12`, `Vulkan`, or `Warp`).
    pub backend: Api,
    /// Hard timeout checked before and between passes (default 5 s).
    pub deadline: Duration,
}

impl Default for SelftestConfig {
    fn default() -> Self {
        Self {
            adapter: "auto".into(),
            backend: Api::Dx12,
            deadline: DEFAULT_DEADLINE,
        }
    }
}

/// Pure candidate metadata for adapter selection (testable without hardware).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterCandidate {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub kind: Kind,
    pub api: Api,
    pub blocked: bool,
}

/// Pure adapter classification derived from [`AdapterCandidate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterSummary {
    pub tier: Tier,
    pub warp: bool,
    pub backend: Api,
    pub adapter_name: String,
}

/// Result of a completed GPU self-test (`contracts/ipc-onboarding.md` §1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelftestReport {
    pub tier: Tier,
    pub warp: bool,
    pub backend: Api,
    pub adapter_name: String,
    pub ms: u32,
}

/// Returns `true` if the adapter is Microsoft's WARP software rasterizer.
#[must_use]
pub fn is_warp_adapter(name: &str, vendor_id: u32) -> bool {
    vendor_id == VENDOR_MICROSOFT || name.to_ascii_lowercase().contains("microsoft basic render")
}

/// Classifies a candidate adapter using the single NFR-025 table in [`crate::adapters::classify_tier`].
#[must_use]
pub fn summarize_adapter(candidate: &AdapterCandidate) -> AdapterSummary {
    let warp = is_warp_adapter(&candidate.name, candidate.vendor_id);
    let kind = if warp { Kind::Software } else { candidate.kind };
    let tier = classify_tier(&candidate.name, candidate.vendor_id, kind);
    let backend = if warp { Api::Warp } else { candidate.api };
    let adapter_name: String = candidate
        .name
        .trim()
        .chars()
        .take(MAX_ADAPTER_NAME_CHARS)
        .collect();
    AdapterSummary {
        tier,
        warp,
        backend,
        adapter_name,
    }
}

fn candidate_id(candidates: &[AdapterCandidate], idx: usize) -> String {
    let c = &candidates[idx];
    if is_warp_adapter(&c.name, c.vendor_id) {
        return WARP_ID.to_owned();
    }
    let k = candidates[..idx]
        .iter()
        .filter(|p| {
            !is_warp_adapter(&p.name, p.vendor_id)
                && (p.vendor_id, p.device_id, p.api) == (c.vendor_id, c.device_id, c.api)
        })
        .count();
    format!("{:04x}:{:04x}:{k}", c.vendor_id, c.device_id)
}

fn pick_preferred(
    candidates: &[AdapterCandidate],
    backend_pref: Api,
    mut pred: impl FnMut(&AdapterCandidate) -> bool,
) -> Option<usize> {
    let mut fallback = None;
    for (idx, c) in candidates.iter().enumerate() {
        if pred(c) {
            if c.api == backend_pref {
                return Some(idx);
            }
            if fallback.is_none() {
                fallback = Some(idx);
            }
        }
    }
    fallback
}

/// Selects an adapter index according to `settings.gpu` (`adapter_pref` + `backend_pref`).
///
/// - `"warp"` or `Api::Warp` picks WARP (else software fallback), never a hardware GPU.
/// - `<vendor>:<device>:<n>` picks that card (preferring `backend_pref`), falling back to `auto`
///   if the card is no longer present.
/// - `"auto"` prefers HighPerformance: non-blocked Discrete -> Integrated -> Other -> WARP -> Software.
#[must_use]
pub fn select_adapter_index(
    candidates: &[AdapterCandidate],
    adapter_pref: &str,
    backend_pref: Api,
) -> Option<usize> {
    if candidates.is_empty() {
        return None;
    }

    if adapter_pref == WARP_ID || backend_pref == Api::Warp {
        return pick_preferred(candidates, Api::Dx12, |c| {
            is_warp_adapter(&c.name, c.vendor_id)
        })
        .or_else(|| pick_preferred(candidates, Api::Dx12, |c| matches!(c.kind, Kind::Software)));
    }

    if adapter_pref != "auto" {
        let mut fallback = None;
        for idx in 0..candidates.len() {
            if candidate_id(candidates, idx) == adapter_pref {
                if candidates[idx].api == backend_pref {
                    return Some(idx);
                }
                if fallback.is_none() {
                    fallback = Some(idx);
                }
            }
        }
        if fallback.is_some() {
            return fallback;
        }
    }

    let usable_hw = |c: &AdapterCandidate, kind: Kind| {
        !c.blocked && !is_warp_adapter(&c.name, c.vendor_id) && c.kind == kind
    };

    pick_preferred(candidates, backend_pref, |c| usable_hw(c, Kind::Discrete))
        .or_else(|| pick_preferred(candidates, backend_pref, |c| usable_hw(c, Kind::Integrated)))
        .or_else(|| pick_preferred(candidates, backend_pref, |c| usable_hw(c, Kind::Other)))
        .or_else(|| {
            pick_preferred(candidates, Api::Dx12, |c| {
                is_warp_adapter(&c.name, c.vendor_id)
            })
        })
        .or_else(|| {
            pick_preferred(candidates, backend_pref, |c| {
                !c.blocked && matches!(c.kind, Kind::Software)
            })
        })
        .or_else(|| {
            pick_preferred(candidates, backend_pref, |c| {
                matches!(c.kind, Kind::Software)
            })
        })
}

/// Runs `pass_count` sequential passes, checking `deadline` before and after every pass.
///
/// # Errors
/// Returns [`SelftestError::Timeout`] if `deadline` is exhausted, or propagates any pass error.
pub fn run_passes_with_deadline<F>(
    pass_count: usize,
    deadline: Duration,
    mut run_pass: F,
) -> Result<u32, SelftestError>
where
    F: FnMut(usize, Duration) -> Result<(), SelftestError>,
{
    let start = Instant::now();
    for pass_idx in 0..pass_count {
        let Some(remaining) = deadline.checked_sub(start.elapsed()) else {
            return Err(SelftestError::Timeout);
        };
        if remaining.is_zero() {
            return Err(SelftestError::Timeout);
        }
        run_pass(pass_idx, remaining)?;
        if start.elapsed() > deadline {
            return Err(SelftestError::Timeout);
        }
    }
    Ok(u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX))
}

/// Encodes `v` (clamped to `[0, 1]`) as IEEE-754 binary16 little-endian bits.
#[allow(clippy::cast_possible_truncation)] // clamped <= 0x3C00 (1.0)
fn f16_bits(v: f32) -> u16 {
    let bits = (v.clamp(0.0, 1.0) * 2f32.powi(-112)).to_bits();
    ((bits + 0x1000) >> 13) as u16
}

fn synthetic_input_f16() -> Vec<[u16; 4]> {
    let total = (SELFTEST_WIDTH as usize) * (SELFTEST_HEIGHT as usize);
    let mut data = Vec::with_capacity(total);
    let w_u16 = u16::try_from(SELFTEST_WIDTH).unwrap_or(u16::MAX);
    let h_u16 = u16::try_from(SELFTEST_HEIGHT).unwrap_or(u16::MAX);
    let inv_w = 1.0 / f32::from(w_u16 - 1);
    let inv_h = 1.0 / f32::from(h_u16 - 1);
    let one = f16_bits(1.0);
    for y in 0..h_u16 {
        let yf = f32::from(y) * inv_h;
        let g = f16_bits(yf);
        for x in 0..w_u16 {
            let xf = f32::from(x) * inv_w;
            let r = f16_bits(xf);
            let b = f16_bits(0.5 * (xf + yf));
            data.push([r, g, b, one]);
        }
    }
    data
}

fn synthetic_lut_f16() -> Vec<[u16; 4]> {
    let n_u16 = u16::try_from(LUT_SIZE).unwrap_or(17);
    let n = usize::from(n_u16);
    let mut data = Vec::with_capacity(n * n * n);
    let denom = f32::from(n_u16 - 1);
    let one = f16_bits(1.0);
    for b in 0..n_u16 {
        let bf = f32::from(b) / denom;
        for g in 0..n_u16 {
            let gf = f32::from(g) / denom;
            for r in 0..n_u16 {
                let rf = f32::from(r) / denom;
                // Gentle warm contrast LUT.
                let out_r = (rf * 1.03).min(1.0);
                let out_g = gf;
                let out_b = bf * 0.97;
                data.push([f16_bits(out_r), f16_bits(out_g), f16_bits(out_b), one]);
            }
        }
    }
    data
}

pub(crate) fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

fn candidate_from_adapter(adapter: &wgpu::Adapter) -> Option<AdapterCandidate> {
    let info = adapter.get_info();
    let api = match info.backend {
        wgpu::Backend::Dx12 => Api::Dx12,
        wgpu::Backend::Vulkan => Api::Vulkan,
        _ => return None,
    };
    let kind = match info.device_type {
        wgpu::DeviceType::DiscreteGpu => Kind::Discrete,
        wgpu::DeviceType::IntegratedGpu => Kind::Integrated,
        wgpu::DeviceType::Cpu => Kind::Software,
        _ => Kind::Other,
    };
    let blocked = BLOCKLIST
        .iter()
        .any(|r| r.vendor_id == info.vendor && r.device_id == info.device);
    Some(AdapterCandidate {
        name: info.name,
        vendor_id: info.vendor,
        device_id: info.device,
        kind,
        api,
        blocked,
    })
}

/// Opens the adapter `config` selects; the export device uses it too.
///
/// # Errors
/// [`SelftestError::GpuUnavailable`] without a DX12 or Vulkan adapter.
pub fn acquire_adapter(
    config: &SelftestConfig,
) -> Result<(wgpu::Adapter, AdapterSummary), SelftestError> {
    let backends = wgpu::Backends::DX12 | wgpu::Backends::VULKAN;
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    let instance = wgpu::Instance::new(desc);

    let enumerated = block_on(instance.enumerate_adapters(backends));
    let mut adapters = Vec::with_capacity(enumerated.len());
    let mut candidates = Vec::with_capacity(enumerated.len());
    for adapter in enumerated {
        if let Some(cand) = candidate_from_adapter(&adapter) {
            adapters.push(adapter);
            candidates.push(cand);
        }
    }

    if let Some(idx) = select_adapter_index(&candidates, &config.adapter, config.backend) {
        let summary = summarize_adapter(&candidates[idx]);
        let adapter = adapters.swap_remove(idx);
        return Ok((adapter, summary));
    }

    // Explicit WARP request: try wgpu's fallback software adapter if enumeration omitted it.
    if config.adapter == WARP_ID || config.backend == Api::Warp {
        let fallback = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: true,
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|_| SelftestError::GpuUnavailable)?;
        let cand = candidate_from_adapter(&fallback).ok_or(SelftestError::GpuUnavailable)?;
        let mut summary = summarize_adapter(&cand);
        if is_warp_adapter(&cand.name, cand.vendor_id) {
            summary.warp = true;
            summary.backend = Api::Warp;
        }
        return Ok((fallback, summary));
    }

    Err(SelftestError::GpuUnavailable)
}

struct SelftestResources {
    blur_pipe: wgpu::ComputePipeline,
    lut_pipe: wgpu::ComputePipeline,
    tone_pipe: wgpu::ComputePipeline,
    bg_blur: wgpu::BindGroup,
    bg_lut: wgpu::BindGroup,
    bg_tone: wgpu::BindGroup,
    _textures: [wgpu::Texture; 3],
}

fn build_textures(device: &wgpu::Device, queue: &wgpu::Queue) -> [wgpu::Texture; 3] {
    let img_extent = wgpu::Extent3d {
        width: SELFTEST_WIDTH,
        height: SELFTEST_HEIGHT,
        depth_or_array_layers: 1,
    };
    let input_pixels = synthetic_input_f16();
    let tex_a = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("selftest_a"),
            size: img_extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&input_pixels),
    );
    let tex_b = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("selftest_b"),
        size: img_extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let lut_pixels = synthetic_lut_f16();
    let lut_tex = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("selftest_lut"),
            size: wgpu::Extent3d {
                width: LUT_SIZE,
                height: LUT_SIZE,
                depth_or_array_layers: LUT_SIZE,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&lut_pixels),
    );
    [tex_a, tex_b, lut_tex]
}

fn build_resources(device: &wgpu::Device, queue: &wgpu::Queue) -> SelftestResources {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("onboarding_selftest_wgsl"),
        source: wgpu::ShaderSource::Wgsl(SELFTEST_WGSL.into()),
    });
    let make_pipeline = |entry: &'static str| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: None,
            module: &module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    };
    let blur_pipe = make_pipeline("pass_blur");
    let lut_pipe = make_pipeline("pass_lut");
    let tone_pipe = make_pipeline("pass_tone");
    let [tex_a, tex_b, lut_tex] = build_textures(device, queue);

    let view_a = tex_a.create_view(&wgpu::TextureViewDescriptor::default());
    let view_b = tex_b.create_view(&wgpu::TextureViewDescriptor::default());
    let view_lut = lut_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let bg_blur = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("selftest_bg_blur"),
        layout: &blur_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view_a),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view_b),
            },
        ],
    });
    let bg_lut = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("selftest_bg_lut"),
        layout: &lut_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view_b),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view_a),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&view_lut),
            },
        ],
    });
    let bg_tone = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("selftest_bg_tone"),
        layout: &tone_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view_a),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view_b),
            },
        ],
    });

    SelftestResources {
        blur_pipe,
        lut_pipe,
        tone_pipe,
        bg_blur,
        bg_lut,
        bg_tone,
        _textures: [tex_a, tex_b, lut_tex],
    }
}

/// Runs the 1 MP × 3-pass compute GPU self-test on a temporary wgpu device (no window/present).
///
/// Must be called on a background blocking thread; blocks until all 3 passes complete, the
/// deadline expires, or the device fails.
///
/// # Errors
/// - [`SelftestError::GpuUnavailable`] if no DX12/Vulkan adapter or compute-capable device exists.
/// - [`SelftestError::DeviceLost`] if the GPU device is lost or reports an uncaptured error.
/// - [`SelftestError::Timeout`] if execution exceeds `config.deadline` (default 5 s).
pub fn run_selftest(config: &SelftestConfig) -> Result<SelftestReport, SelftestError> {
    let (adapter, summary) = acquire_adapter(config)?;
    let limits = adapter.limits();
    if limits.max_texture_dimension_2d < SELFTEST_WIDTH
        || limits.max_texture_dimension_3d < LUT_SIZE
        || limits.max_compute_workgroup_size_x < WG
        || limits.max_compute_workgroup_size_y < WG
        || limits.max_compute_invocations_per_workgroup < WG * WG
    {
        return Err(SelftestError::GpuUnavailable);
    }

    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("onboarding_selftest"),
        required_features: wgpu::Features::empty(),
        required_limits: limits,
        ..Default::default()
    }))
    .map_err(|_| SelftestError::GpuUnavailable)?;

    let device_lost = Arc::new(AtomicBool::new(false));
    {
        let lost = Arc::clone(&device_lost);
        device.set_device_lost_callback(move |reason, _| {
            if !matches!(reason, wgpu::DeviceLostReason::Destroyed) {
                lost.store(true, Ordering::SeqCst);
            }
        });
    }
    {
        let lost = Arc::clone(&device_lost);
        device.on_uncaptured_error(Arc::new(move |_| {
            lost.store(true, Ordering::SeqCst);
        }));
    }

    let res = build_resources(&device, &queue);
    if device_lost.load(Ordering::SeqCst) {
        return Err(SelftestError::DeviceLost);
    }

    let passes = [
        (&res.blur_pipe, &res.bg_blur, "selftest_pass_blur"),
        (&res.lut_pipe, &res.bg_lut, "selftest_pass_lut"),
        (&res.tone_pipe, &res.bg_tone, "selftest_pass_tone"),
    ];
    let gx = SELFTEST_WIDTH.div_ceil(WG);
    let gy = SELFTEST_HEIGHT.div_ceil(WG);

    let ms = run_passes_with_deadline(passes.len(), config.deadline, |pass_idx, remaining| {
        if device_lost.load(Ordering::SeqCst) {
            return Err(SelftestError::DeviceLost);
        }
        let (pipeline, bind_group, label) = passes[pass_idx];
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        {
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(label),
                timestamp_writes: None,
            });
            cpass.set_pipeline(pipeline);
            cpass.set_bind_group(0, bind_group, &[]);
            cpass.dispatch_workgroups(gx, gy, 1);
        }
        let submission_index = queue.submit([encoder.finish()]);
        match device.poll(wgpu::PollType::Wait {
            submission_index,
            timeout: Some(remaining),
        }) {
            Ok(_) => {}
            Err(wgpu::PollError::Timeout) => return Err(SelftestError::Timeout),
            Err(_) => return Err(SelftestError::DeviceLost),
        }
        if device_lost.load(Ordering::SeqCst) {
            return Err(SelftestError::DeviceLost);
        }
        Ok(())
    })?;

    Ok(SelftestReport {
        tier: summary.tier,
        warp: summary.warp,
        backend: summary.backend,
        adapter_name: summary.adapter_name,
        ms,
    })
}
