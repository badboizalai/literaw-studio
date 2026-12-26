//! SPEC-M04 T-M04-08 — A04 dispatch and Rust/WGSL uniform layout.

#![allow(clippy::cast_precision_loss, clippy::unwrap_used, clippy::expect_used)]

#[allow(clippy::cast_possible_truncation)] // shared synthetic fixture conversions
mod demosaic_util;

use std::mem::{offset_of, size_of};

use literaw_core::analysis::mask_refine::{
    Affine2, Capability, MaskClass, MaskPlane, MaskRefine, MaskSet, MaskSource,
};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::GuideSource;
use literaw_core::params::mask::MaskError;
use literaw_gpu::nodes::mask_refine::{
    MASK_REFINE_WGSL, MaskRefineInput, MaskRefineParams, MaskRefinePass,
};
use wgpu::{Device, Queue, Texture};

#[cfg(not(windows))]
use demosaic_util::gpu;

// The Windows parity test explicitly uses the DX12 software adapter.
#[cfg(windows)]
fn gpu() -> Option<(Device, Queue)> {
    use std::future::Future;
    use std::task::{Context, Poll, Waker};
    fn run<F: Future>(future: F) -> F::Output {
        let mut future = std::pin::pin!(future);
        let mut ctx = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(result) = future.as_mut().poll(&mut ctx) {
                return result;
            }
        }
    }
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(desc);
    let adapter = run(instance.request_adapter(&wgpu::RequestAdapterOptions {
        force_fallback_adapter: true,
        ..wgpu::RequestAdapterOptions::default()
    }))
    .expect("DX12 WARP adapter");
    let info = adapter.get_info();
    assert_eq!(info.device_type, wgpu::DeviceType::Cpu, "{info:?}");
    eprintln!("adapter: {info:?}");
    Some(run(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("WARP device"))
}

struct Grid;
impl CoordMap for Grid {
    fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
        let step = 2f32.powi(level.into());
        [y * step / 23.0, 1.0 - x * step / 41.0]
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        [23, 41]
    }
}

impl GuideSource for Grid {
    fn oklab(&self, r: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        Ok((r.y..r.y + r.h)
            .flat_map(|y| {
                (r.x..r.x + r.w).map(move |x| {
                    [
                        0.45 + y as f32 / 200.0,
                        if x < 21 { 0.08 } else { -0.08 },
                        x as f32 / 150.0,
                    ]
                })
            })
            .collect())
    }
}

fn read_r8(device: &Device, queue: &Queue, texture: &Texture) -> Vec<u8> {
    let stride = texture
        .width()
        .next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride) * u64::from(texture.height()),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| tx.send(result).unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    rx.recv().unwrap().unwrap();
    let bytes = buffer.slice(..).get_mapped_range().unwrap();
    bytes
        .chunks_exact(stride as usize)
        .flat_map(|row| row[..texture.width() as usize].iter().copied())
        .collect()
}

// TC-INT-PARSE-005: A04 GPU vs CPU R8 mean ≤ 1/255, max ≤ 3/255.
#[test]
fn mask_refine_gpu_matches_cpu() {
    let Some((device, queue)) = gpu() else {
        assert!(
            std::env::var_os("LITERAW_REQUIRE_GPU").is_none(),
            "wgpu adapter required"
        );
        eprintln!("SKIP mask_refine_gpu_matches_cpu: no wgpu adapter");
        return;
    };
    let pass = MaskRefinePass::new(&device);
    let (mut masks, class) = fixture();
    // The token type is inferred from core's API; GPU has no tokio-util dependency.
    #[allow(clippy::default_trait_access)]
    let cancel = Default::default();
    let refine = MaskRefine::new(&Grid, [41, 23], &Grid);
    for (case, level, x, y, w, h) in [
        ("probability full", 0, 0, 0, 41, 23),
        ("probability tile", 0, 14, 4, 19, 17),
        ("box mip", 3, 0, 0, 6, 3),
        ("polygon", 0, 0, 0, 41, 23),
    ] {
        if case == "polygon" {
            masks.global.get_mut(&class).unwrap().source = MaskSource::Polygon;
        }
        let region = RenderRegion { level, x, y, w, h };
        let tile = refine
            .prepare_tile(&masks, class, None, region, &cancel)
            .unwrap()
            .unwrap();
        let cpu = refine
            .mask_at(&masks, class, None, region, &cancel)
            .unwrap();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let dst = pass
            .encode(&device, &mut encoder, tile.gpu_input())
            .unwrap();
        queue.submit([encoder.finish()]);
        assert_eq!(dst.format(), wgpu::TextureFormat::R8Unorm);
        let result = read_r8(&device, &queue, &dst);
        assert_eq!(result.len(), cpu.len());
        let deltas: Vec<_> = cpu
            .iter()
            .zip(result)
            .map(|(&a, b)| a.abs_diff(b))
            .collect();
        let mean = deltas.iter().map(|&d| f64::from(d)).sum::<f64>() / deltas.len() as f64;
        let max = deltas.into_iter().max().unwrap();
        eprintln!("TC-INT-PARSE-005 {case}: mean {mean:.6}/255, max {max}/255");
        assert!(mean <= 1.0 && max <= 3);
    }
}

// TC-INT-PARSE-005 (DoD): Naga validates the WGSL and reflects every Rust uniform member.
#[test]
fn mask_refine_wgsl_uniform_offsets() {
    let shader = naga::front::wgsl::parse_str(MASK_REFINE_WGSL).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&shader)
    .unwrap();
    let params = shader
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some("MaskRefineParams"))
        .unwrap()
        .1;
    let naga::TypeInner::Struct { members, span } = &params.inner else {
        panic!("uniform is not a struct");
    };
    assert_eq!(*span as usize, size_of::<MaskRefineParams>());
    assert_eq!(
        members
            .iter()
            .map(|m| (m.name.as_deref().unwrap(), m.offset as usize))
            .collect::<Vec<_>>(),
        [
            ("source_size", offset_of!(MaskRefineParams, source_size)),
            ("padded_size", offset_of!(MaskRefineParams, padded_size)),
            ("out_offset", offset_of!(MaskRefineParams, out_offset)),
            ("out_size", offset_of!(MaskRefineParams, out_size)),
            ("radius", offset_of!(MaskRefineParams, radius)),
            ("spatial_exp", offset_of!(MaskRefineParams, spatial_exp)),
            ("row_words", offset_of!(MaskRefineParams, row_words)),
            ("_pad", offset_of!(MaskRefineParams, _pad)),
        ]
    );
}

// TC-INT-PARSE-005 (DoD): bounded 4096 working set, including the worst allowed padded tile.
#[test]
fn mask_refine_4096_fits_vram_budget() {
    let peak = MaskRefinePass::working_bytes([4096, 4096], [1536, 1536], [1536, 1536]);
    eprintln!("A04 4096 peak resource payload: {peak} B");
    assert!(peak <= 200_000_000);

    let Some((device, _)) = gpu() else { return };
    let pass = MaskRefinePass::new(&device);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let source = vec![0; 4096 * 4096];
    let positions = vec![[0.5; 2]; 1536 * 1536];
    let guide = vec![[0.5; 3]; positions.len()];
    let _out = pass
        .encode(
            &device,
            &mut encoder,
            MaskRefineInput {
                source: &source,
                source_size: [4096, 4096],
                positions: &positions,
                guide: &guide,
                padded_size: [1536, 1536],
                out_offset: [0, 0],
                out_size: [1536, 1536],
                sigma_s: 2.0,
            },
        )
        .unwrap();
    // Keep the encoder and texture alive: all per-tile resources coexist here.
    if let Some(report) = device.generate_allocator_report() {
        eprintln!(
            "A04 4096 live backend allocations: {} B",
            report.total_allocated_bytes
        );
        assert!(report.total_allocated_bytes <= 200_000_000);
    }
}

fn fixture() -> (MaskSet, MaskClass) {
    let plane = MaskPlane::new(
        11,
        13,
        Affine2 {
            m: [[0.07, -0.012, 0.15], [0.018, 0.062, 0.06]],
        },
        (0..143u8)
            .map(|i| i.wrapping_mul(41).wrapping_add(47))
            .collect(),
        1.0,
        MaskSource::Classic,
    );
    let class = MaskClass::Hair;
    let masks = MaskSet {
        capability: Capability::Full,
        faceset_hash: [0; 32],
        mask_w: 11,
        mask_h: 13,
        global: [(class, plane)].into(),
        faces: Vec::new(),
        face_owner: None,
        models: Vec::new(),
        impl_version: 1,
    };
    (masks, class)
}
