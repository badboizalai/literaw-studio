//! SPEC-P08 T-P08-08 — TC-INT-PIPE-006: N13 trong Mega-Pass khớp `LookResolved::apply` (CPU).

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)]

mod demosaic_util;

use std::cell::Cell;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

use demosaic_util::{gpu, read_f16, readback};
use literaw_color::drt::{DRT_V1, forward, inverse};
use literaw_color::lut::{CubeFile, LookParamsGpu, Lut1d, Lut3d, LutLimits, lerp1d, tetra};
use literaw_color::measure::{Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_core::nodes::grading::masks::GRADING_CONSTS;
use literaw_core::nodes::grading::{GradingParamsGpu, GradingResolved};
use literaw_core::nodes::hsl::bands::{BandCenters, HSL_CONSTS};
use literaw_core::nodes::hsl::{HslParamsGpu, HslResolved, hsl_apply};
use literaw_core::nodes::look::LookResolved;
use literaw_core::nodes::look::encode::InputSpace;
use literaw_core::params::{Grading, Hsl, HslBand, SkinProtectScope, Wheel};
use literaw_gpu::lut_cache::{GpuLut, LutCache, LutRef};
use literaw_gpu::megapass::{Look, MEGA_WGSL, MegaPass};
use wgpu::util::DeviceExt;

/// Thứ tự = `LookParams.input_space`.
const SPACES: [InputSpace; 3] = [
    InputSpace::DisplaySrgb,
    InputSpace::DisplayRec709G24,
    InputSpace::SceneLogLiteraw,
];
/// Bề rộng không chia hết cho workgroup 16.
const W: u32 = 100;
const F32: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const F16: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

fn lut3d(n: u8, min: [f32; 3], max: [f32; 3], f: impl Fn([f32; 3]) -> [f32; 3]) -> Lut3d {
    let at = |i: u8| f32::from(i) / f32::from(n - 1);
    let mut data = Vec::new();
    for b in 0..n {
        for g in 0..n {
            data.extend((0..n).map(|r| f([at(r), at(g), at(b)])));
        }
    }
    Lut3d {
        size: u32::from(n),
        domain_min: min,
        domain_max: max,
        data,
    }
}

fn cube(shaper: Option<Lut1d>, lut3d: Option<Lut3d>) -> Arc<CubeFile> {
    Arc::new(CubeFile {
        title: None,
        shaper,
        lut3d,
    })
}

fn identity() -> Arc<CubeFile> {
    cube(None, Some(lut3d(2, [0.0; 3], [1.0; 3], |e| e)))
}

/// Teal-orange phi tuyến 33³.
fn teal() -> Arc<CubeFile> {
    let f = |[r, g, b]: [f32; 3]| {
        let l = 0.25 * r + 0.65 * g + 0.1 * b;
        [
            r + 0.15 * l * (1.0 - r),
            g * (0.92 + 0.08 * l),
            b + 0.2 * (1.0 - l) * (1.0 - b) - 0.15 * l * b,
        ]
    };
    cube(None, Some(lut3d(33, [0.0; 3], [1.0; 3], f)))
}

/// Shaper có miền riêng từng kênh, rồi 3D 17³ có DOMAIN và đảo R↔B.
fn shaped() -> Arc<CubeFile> {
    let shaper = Lut1d {
        size: 5,
        domain_min: [0.0, 0.05, -0.1],
        domain_max: [1.0, 0.9, 1.2],
        data: vec![[0.05; 3], [0.2; 3], [0.5; 3], [0.85; 3], [0.95; 3]],
    };
    let swap = |[r, g, b]: [f32; 3]| [b, 0.8 * g + 0.1, r * r];
    cube(
        Some(shaper),
        Some(lut3d(17, [-0.1, 0.0, 0.1], [1.0, 1.1, 0.9], swap)),
    )
}

fn only_1d() -> Arc<CubeFile> {
    let mut c = (*shaped()).clone();
    c.lut3d = None;
    Arc::new(c)
}

/// Giá trị ra tới 1,5 (REQ-P08-16).
fn hdr() -> Arc<CubeFile> {
    let f = |e: [f32; 3]| e.map(|v| 1.5 * v * v);
    cube(None, Some(lut3d(9, [0.0; 3], [1.0; 3], f)))
}

/// Lưới 11³ ở 1× và 8× (HDR), kênh âm nhỏ, dải da, ramp xám.
fn chart() -> Vec<[f32; 4]> {
    let mut px = Vec::new();
    for scale in [1.0, 8.0] {
        let axis: Vec<f32> = (0..11u8).map(|i| scale * f32::from(i) / 10.0).collect();
        for &r in &axis {
            for &g in &axis {
                px.extend(axis.iter().map(|&b| [r, g, b, 1.0]));
            }
        }
    }
    for i in 0..200u8 {
        let v = f32::from(i) / 200.0;
        px.push([v, 0.6 * v, 0.4 * v, 1.0]);
        px.push([v, -0.02 * v, 0.3, 1.0]);
        px.push([v, v, v, 1.0]);
    }
    px.resize(px.len().next_multiple_of(W as usize), [0.0; 4]);
    px
}

struct Case {
    name: String,
    look: LookResolved,
    mask: Option<f32>,
}

fn case(
    name: &str,
    chain: &[(&Arc<CubeFile>, InputSpace)],
    amount: f32,
    skin_protect: f32,
    mask: Option<f32>,
) -> Case {
    let spaces: Vec<_> = chain.iter().map(|c| c.1).collect();
    Case {
        name: format!("{name} {spaces:?} a={amount} k={skin_protect} mask={mask:?}"),
        look: LookResolved {
            chain: chain.iter().map(|(c, s)| (Arc::clone(c), *s)).collect(),
            amount,
            skin_protect,
            skin_scope: SkinProtectScope::Lut,
        },
        mask,
    }
}

fn cases() -> Vec<Case> {
    let (id, teal, shaped, only_1d, hdr) = (identity(), teal(), shaped(), only_1d(), hdr());
    let mut out = Vec::new();
    for s in SPACES {
        out.push(case("đồng nhất", &[(&id, s)], 1.0, 0.0, None));
        for a in [0.5, 1.0, 2.0] {
            out.push(case("teal", &[(&teal, s)], a, 0.0, None));
        }
        out.push(case("teal", &[(&teal, s)], 1.0, 0.6, None));
        out.push(case("teal", &[(&teal, s)], 2.0, 1.0, Some(0.5)));
        out.push(case("shaper + 3D", &[(&shaped, s)], 1.0, 0.0, None));
        out.push(case("1D", &[(&only_1d, s)], 0.7, 0.0, None));
        out.push(case("HDR", &[(&hdr, s)], 1.0, 0.0, None));
        for s1 in SPACES {
            for (a, k) in [(0.01, 0.0), (0.5, 0.6), (1.0, 0.0), (1.0, 0.6), (2.0, 0.0)] {
                out.push(case("chuỗi", &[(&teal, s), (&shaped, s1)], a, k, None));
            }
        }
    }
    out
}

struct Host {
    device: wgpu::Device,
    queue: wgpu::Queue,
    mega: MegaPass,
}

impl Host {
    fn new(store: wgpu::TextureFormat) -> Option<Self> {
        let (device, queue) = gpu()?;
        let mega = MegaPass::new(&device, &queue, store);
        Some(Self {
            device,
            queue,
            mega,
        })
    }

    fn texture(&self, format: wgpu::TextureFormat, data: &[u8]) -> wgpu::Texture {
        let texel = format.block_copy_size(None).expect("texel size");
        self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: W,
                    height: data.len() as u32 / texel / W,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            data,
        )
    }

    fn run(&mut self, px: &[[f32; 4]], c: &Case) -> Vec<f32> {
        let src = self.texture(F32, bytemuck::cast_slice(px));
        let mask = c.mask.map(|m| {
            let v = vec![m; px.len()];
            self.texture(wgpu::TextureFormat::R32Float, bytemuck::cast_slice(&v))
        });
        let mut chain = c.look.chain.iter().map(|(cube, space)| {
            let lut = GpuLut::upload(&self.device, &self.queue, cube);
            let space = SPACES.iter().position(|s| s == space).expect("space");
            (Arc::new(lut), space as u32)
        });
        let look = Look {
            first: chain.next(),
            second: chain.next(),
            amount: c.look.amount,
            skin_protect: c.look.skin_protect,
            skin_scope: u32::from(c.look.skin_scope == SkinProtectScope::ColorStack),
            mask: mask.as_ref(),
        };
        drop(chain);
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out = self
            .mega
            .encode(&self.device, &mut enc, &src, None, None, Some(&look));
        self.queue.submit([enc.finish()]);
        if out.format() == F32 {
            readback(&self.device, &self.queue, &out)
        } else {
            read_f16(&self.device, &self.queue, &out)
        }
    }
}

fn rgb(p: &[f32]) -> [f32; 3] {
    [p[0], p[1], p[2]]
}

/// Mega-Pass với `rgba32float` và entry point chỉ tra LUT (e.w > 0,5 ⇒ LUT thứ hai).
fn probe_wgsl() -> String {
    MEGA_WGSL.replace("<rgba16float, write>", "<rgba32float, write>")
        + "
@compute @workgroup_size(16, 16, 1)
fn probe(@builtin(global_invocation_id) id : vec3<u32>) {
  if (any(id.xy >= textureDimensions(src))) { return; }
  let e = textureLoad(src, id.xy, 0);
  textureStore(dst, id.xy, vec4<f32>(look_lookup(e.w > 0.5, e.xyz), 0.0));
}
"
}

// TC-INT-PIPE-006, AC-P08-03: 10⁵ điểm, cùng `e` trên CPU và GPU, lệch ≤ 1e-5/kênh ở cả hai vị trí chuỗi
#[test]
fn lookup_matches_cpu() {
    let Some(host) = Host::new(F32) else {
        eprintln!("SKIP lookup_matches_cpu: không có adapter wgpu");
        return;
    };
    let (device, queue) = (&host.device, &host.queue);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("look probe"),
        source: wgpu::ShaderSource::Wgsl(probe_wgsl().into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("look probe"),
        layout: None,
        module: &module,
        entry_point: Some("probe"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    // LCG 32-bit, 16 bit cao.
    let seed = Cell::new(1u32);
    let noise = || {
        seed.set(
            seed.get()
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223),
        );
        f32::from((seed.get() >> 16) as u16) / 65535.0
    };
    // Cả ngoài miền [0, 1].
    let e: Vec<[f32; 4]> = (0..100_000)
        .map(|_| {
            let [r, g, b] = [(); 3].map(|()| 1.2 * noise() - 0.1);
            [r, g, b, noise().round()]
        })
        .collect();
    let src = host.texture(F32, bytemuck::cast_slice(&e));

    let mut luts = vec![shaped(), only_1d(), hdr()];
    for n in [2, 17, 33, 65] {
        luts.push(cube(None, Some(lut3d(n, [0.0; 3], [1.0; 3], |e| e))));
        let random = |_| [(); 3].map(|()| noise());
        luts.push(cube(None, Some(lut3d(n, [0.0; 3], [1.0; 3], random))));
    }
    for cube in &luts {
        let lut = GpuLut::upload(device, queue, cube);
        let domain = |f: fn(&Lut3d) -> [f32; 3]| {
            let [r, g, b] = cube.lut3d.as_ref().map_or([0.0; 3], f);
            [r, g, b, 0.0]
        };
        let params = LookParamsGpu {
            domain_min: domain(|l| l.domain_min),
            domain_max: domain(|l| l.domain_max),
            size3d: cube.lut3d.as_ref().map_or(0, |l| l.size),
            size1d: cube.shaper.as_ref().map_or(0, |l| l.size),
            ..bytemuck::Zeroable::zeroed()
        };
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let dst = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: src.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: F32,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let views = [&src, &dst, &lut.lut3d]
            .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let view = |binding, i: usize| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(&views[i]),
        };
        let buffers = [&params, &lut.lut1d];
        let buffer = |binding, i: usize| wgpu::BindGroupEntry {
            binding,
            resource: buffers[i].as_entire_binding(),
        };
        let bind = |group, entries: &[wgpu::BindGroupEntry<'_>]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(group),
                entries,
            })
        };
        let io = bind(0, &[view(0, 0), view(1, 1)]);
        // Cùng một LUT ở cả hai vị trí.
        let slots = bind(
            3,
            &[
                buffer(0, 0),
                view(1, 2),
                buffer(2, 1),
                buffer(4, 0),
                view(5, 2),
                buffer(6, 1),
            ],
        );
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &io, &[]);
        pass.set_bind_group(3, &slots, &[]);
        pass.dispatch_workgroups(src.width().div_ceil(16), src.height().div_ceil(16), 1);
        drop(pass);
        queue.submit([enc.finish()]);

        let got = readback(device, queue, &dst);
        let mut worst = 0.0f32;
        for (e, g) in e.iter().zip(got.chunks_exact(4)) {
            let o = cube.shaper.as_ref().map_or(rgb(e), |s| lerp1d(s, rgb(e)));
            let o = cube.lut3d.as_ref().map_or(o, |l| tetra(l, o));
            for i in 0..3 {
                let d = (o[i] - g[i]).abs();
                assert!(d <= 1e-5, "{e:?}: CPU {o:?}, GPU {g:?}");
                worst = worst.max(d);
            }
        }
        let size = |n: Option<u32>| n.unwrap_or(0);
        eprintln!(
            "1D {} + 3D {}: max|Δ| {worst:e}",
            size(cube.shaper.as_ref().map(|l| l.size)),
            size(cube.lut3d.as_ref().map(|l| l.size))
        );
    }
}

// TC-INT-PIPE-006: cả N13 với một LUT, ≤ 1e-5/kênh ở hiển thị tuyến tính (sau DRT). Chuỗi chỉ in số đo,
// ngưỡng là MT-1 bên dưới: mã hóa lại kênh ≈ 0 sang γ 2,4/log khuếch đại sai số làm tròn f32 (verification §6).
#[test]
fn n13_matches_cpu_display_linear() {
    let Some(mut host) = Host::new(F32) else {
        eprintln!("SKIP n13_matches_cpu_display_linear: không có adapter wgpu");
        return;
    };
    let px = chart();
    for c in cases() {
        let mut worst = 0.0f32;
        for (p, g) in px.iter().zip(host.run(&px, &c).chunks_exact(4)) {
            let cpu = forward(c.look.apply(rgb(p), c.mask), &DRT_V1);
            let gpu = forward(rgb(g), &DRT_V1);
            for i in 0..3 {
                worst = worst.max((cpu[i] - gpu[i]).abs());
            }
        }
        eprintln!("{}: max|Δy| {worst:e}", c.name);
        assert!(
            c.look.chain.len() > 1 || worst <= 1e-5,
            "{}: {worst:e}",
            c.name
        );
    }
}

// TC-INT-PIPE-006, REQ-P08-15: MT-1 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (texture ra binary16)
#[test]
fn n13_gpu_matches_cpu_mt1() {
    let Some(mut host) = Host::new(F16) else {
        eprintln!("SKIP n13_gpu_matches_cpu_mt1: không có adapter wgpu");
        return;
    };
    let mt = Mt0::new().expect("mt");
    let px = chart();
    for c in cases() {
        let got: Vec<_> = host
            .run(&px, &c)
            .chunks_exact(4)
            .map(|g| mt.mt1(rgb(g)))
            .collect();
        let cpu: Vec<_> = px
            .iter()
            .map(|p| mt.mt1(c.look.apply(rgb(p), c.mask)))
            .collect();
        let s = image_stats(&got, &cpu, None);
        eprintln!("{}: {s:?}", c.name);
        assert!(
            s.mean <= 0.1 && s.p95 <= 0.5 && s.max <= 1.0,
            "{}: {s:?}",
            c.name
        );
    }
}

// REQ-P08-08: amount 0 ⇒ bỏ qua N13, giữ nguyên bit
#[test]
fn amount_zero_is_bit_exact() {
    let Some(mut host) = Host::new(F32) else {
        eprintln!("SKIP amount_zero_is_bit_exact: không có adapter wgpu");
        return;
    };
    let px: Vec<[f32; 4]> = chart().iter().map(|p| [p[0], p[1], p[2], 1.0]).collect();
    let (film, user) = (teal(), shaped());
    let chain = [(&film, SPACES[0]), (&user, SPACES[2])];
    let got = host.run(&px, &case("a = 0", &chain, 0.0, 1.0, None));
    assert_eq!(got, px.as_flattened());
}

// TC-INT-PIPE-019 (N13), REQ-P08-16: NaN/±Inf coi = 0, đầu ra hữu hạn
#[test]
fn stress_inputs_stay_finite() {
    let Some(mut host) = Host::new(F32) else {
        eprintln!("SKIP stress_inputs_stay_finite: không có adapter wgpu");
        return;
    };
    let vals = [
        0.0,
        1e-40,
        -1e-3,
        1.0,
        65536.0,
        -65536.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut px = Vec::new();
    for r in vals {
        for g in vals {
            px.extend(vals.map(|b| [r, g, b, 1.0]));
        }
    }
    px.resize(px.len().next_multiple_of(W as usize), [0.0; 4]);
    let clean: Vec<[f32; 4]> = px
        .iter()
        .map(|c| c.map(|v| if v.is_finite() { v } else { 0.0 }))
        .collect();
    for c in cases() {
        let got = host.run(&px, &c);
        assert!(got.iter().all(|v| v.is_finite()), "{}", c.name);
        assert_eq!(got, host.run(&clean, &c), "{}: NaN/Inf khác 0", c.name);
    }
}

// Plan §2.11: nạp nền, giữ LUT cũ tới khi LUT mới ở trên GPU; LRU 4
#[test]
fn cache_keeps_old_lut_until_uploaded_and_evicts_lru() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP cache_keeps_old_lut_until_uploaded_and_evicts_lru: không có adapter wgpu");
        return;
    };
    let (tx, rx) = channel();
    let mut cache = LutCache::new(device, queue, move || {
        let _ = tx.send(());
    });
    let cube = teal();
    let want = |id: &'static str| LutRef {
        id,
        cube: &cube,
        input_space: 0,
    };
    let ready = || {
        rx.recv_timeout(Duration::from_secs(30))
            .expect("LUT nạp xong");
    };

    let mut shown = None;
    assert!(!cache.update(&mut shown, want("a"), None));
    assert!(shown.is_none());
    // Gọi lại khi đang nạp không nạp lần hai.
    cache.update(&mut shown, want("a"), None);
    ready();
    assert!(cache.update(&mut shown, want("a"), None));
    let a = Arc::clone(&shown.as_ref().expect("shown").0.0);

    // Chuỗi mới chưa đủ LUT: cả chuỗi cũ được giữ.
    assert!(!cache.update(&mut shown, want("a"), Some(want("b"))));
    let (first, second) = shown.as_ref().expect("shown");
    assert!(Arc::ptr_eq(&first.0, &a) && second.is_none());
    ready();
    assert!(cache.update(&mut shown, want("a"), Some(want("b"))));
    assert!(shown.as_ref().expect("shown").1.is_some());
    assert!(rx.try_recv().is_err(), "nạp thừa");

    // "b" cũ nhất sau khi "a" được dùng lại ⇒ bị loại khi thêm c, d, e.
    for id in ["c", "d", "e"] {
        assert!(cache.update(&mut shown, want("a"), None));
        cache.update(&mut shown, want(id), None);
        ready();
        assert!(cache.update(&mut shown, want(id), None));
    }
    assert_eq!(cache.len(), LutLimits::GPU_CACHE_LUTS);
    assert!(cache.update(&mut shown, want("a"), None));
    assert!(!cache.update(&mut shown, want("b"), None));
}

fn hsl_uniform(p: &HslResolved) -> HslParamsGpu {
    let b = BandCenters::compute();
    let split = |v: [f64; 8]| std::array::from_fn(|i| std::array::from_fn(|j| v[i * 4 + j] as f32));
    let hue = std::array::from_fn(|k| {
        let gap = if p.h[k] >= 0.0 {
            b.gap_pos[k]
        } else {
            b.gap_neg[k]
        };
        p.h[k] / 100.0 * HSL_CONSTS.hue_frac * gap
    });
    HslParamsGpu {
        centers: split(b.c),
        gap_pos: split(b.gap_pos),
        gap_neg: split(b.gap_neg),
        hue: split(hue),
        sat: split(p.s.map(|v| v / 100.0)),
        lum: split(p.l.map(|v| HSL_CONSTS.lum_ev * v / 100.0)),
        consts: [
            HSL_CONSTS.gate_lo as f32,
            HSL_CONSTS.gate_hi as f32,
            f32::from(u8::from(p.has_bands())),
            0.0,
        ],
        vibsat: [0.0; 4],
    }
}

fn grading_uniform(g: &Grading) -> GradingParamsGpu {
    let r = GradingResolved::from_params(g);
    let k = GRADING_CONSTS;
    let tint = r.tint.map(|t| t.map(|v| (k.kappa * v) as f32));
    let pivot = 0.5 - 0.25 * f64::from(g.balance) / 100.0;
    let y_max = DRT_V1.y_max as f32;
    GradingParamsGpu {
        tint_sm: [tint[0][0], tint[0][1], tint[1][0], tint[1][1]],
        tint_hg: [tint[2][0], tint[2][1], tint[3][0], tint[3][1]],
        lum: r.lum.map(|v| (k.lum_ev * v) as f32),
        masks: [
            (0.6 * pivot) as f32,
            (pivot + 0.4 * (1.0 - pivot)) as f32,
            (k.tau_min + k.tau_span * f64::from(g.blending) / 100.0) as f32,
            f32::from(u8::from(!r.is_identity())),
        ],
        lp: [y_max, inverse([y_max; 3], &DRT_V1)[0], 0.0, 0.0],
        pad: [0.0; 4],
    }
}

// TC-UNIT-PRF-008 & TC-INT-PIPE-006 (CHG-007, REQ-P08-30):
// Mega-Pass N11 (HSL) + N12 (Grading) + N13 (`skin_scope = color_stack`, cả có LUT và không LUT)
// khớp CPU `LookResolved::apply_with_color_stack` theo MT-1.
#[test]
fn color_stack_gpu_matches_cpu_mt1() {
    let Some(mut host) = Host::new(F16) else {
        eprintln!("SKIP color_stack_gpu_matches_cpu_mt1: không có adapter wgpu");
        return;
    };
    let mt = Mt0::new().expect("mt");
    let work = OklabWork::new().expect("oklab");
    let centers = BandCenters::compute();
    let px = chart();
    let src = host.texture(F32, bytemuck::cast_slice(&px));

    let hsl = HslResolved::from_params(
        &Hsl {
            red: HslBand {
                h: -20,
                s: 15,
                l: 0,
            },
            orange: HslBand {
                h: -35,
                s: 20,
                l: 0,
            },
            ..Hsl::default()
        },
        0,
        0,
    );
    let grading_p = Grading {
        shadows: Wheel {
            h: 205,
            s: 35,
            l: 0,
        },
        mids: Wheel {
            h: 195,
            s: 25,
            l: 0,
        },
        ..Grading::default()
    };
    let grading = GradingResolved::from_params(&grading_p);
    let hsl_gpu = hsl_uniform(&hsl);
    let grading_gpu = grading_uniform(&grading_p);
    let hsl_bytes: &[u8; 224] = bytemuck::cast_ref(&hsl_gpu);
    let grading_bytes: &[u8; 96] = bytemuck::cast_ref(&grading_gpu);
    host.mega.set_grading(Some(grading_bytes));

    let teal_cube = teal();
    let teal_gpu = Arc::new(GpuLut::upload(&host.device, &host.queue, &teal_cube));

    for (label, with_lut, amount, k, mask_val) in [
        ("color_stack + LUT @60", true, 1.0, 0.6, None),
        ("color_stack + LUT @100 mask 0.5", true, 1.0, 1.0, Some(0.5)),
        ("color_stack không LUT @60", false, 0.0, 0.6, None),
    ] {
        let mask_tex = mask_val.map(|m| {
            let v = vec![m; px.len()];
            host.texture(wgpu::TextureFormat::R32Float, bytemuck::cast_slice(&v))
        });
        let gpu_look = Look {
            first: with_lut.then(|| (Arc::clone(&teal_gpu), 0)),
            second: None,
            amount,
            skin_protect: k,
            skin_scope: 1,
            mask: mask_tex.as_ref(),
        };
        let mut enc = host
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out = host.mega.encode(
            &host.device,
            &mut enc,
            &src,
            None,
            Some(hsl_bytes),
            Some(&gpu_look),
        );
        host.queue.submit([enc.finish()]);
        let got: Vec<_> = read_f16(&host.device, &host.queue, &out)
            .chunks_exact(4)
            .map(|g| mt.mt1(rgb(g)))
            .collect();

        let cpu_look = LookResolved {
            chain: if with_lut {
                vec![(Arc::clone(&teal_cube), InputSpace::DisplaySrgb)]
            } else {
                Vec::new()
            },
            amount,
            skin_protect: k,
            skin_scope: SkinProtectScope::ColorStack,
        };
        let cpu: Vec<_> = px
            .iter()
            .map(|p| {
                let x11 = rgb(p);
                let after_n11 = hsl_apply(&work, &centers, &hsl, x11.map(f64::from));
                let x13_in = grading
                    .apply(&work, &GRADING_CONSTS, after_n11)
                    .map(|v| v as f32);
                mt.mt1(cpu_look.apply_with_color_stack(x13_in, x11, mask_val))
            })
            .collect();
        let s = image_stats(&got, &cpu, None);
        eprintln!("{label}: {s:?}");
        assert!(
            s.mean <= 0.1 && s.p95 <= 0.5 && s.max <= 1.0,
            "{label}: {s:?}"
        );
    }
}

// TC-INT-PIPE-006: `MegaPass::encode_into` tái dùng cùng một texture đích qua nhiều khung hình
// và cho kết quả giống từng bit so với `MegaPass::encode`.
#[test]
fn encode_into_reuses_dst_and_matches_encode() {
    let Some(mut host) = Host::new(F16) else {
        eprintln!("SKIP encode_into_reuses_dst_and_matches_encode: không có adapter wgpu");
        return;
    };
    let px = chart();
    let src = host.texture(F32, bytemuck::cast_slice(&px));
    let dst = host.mega.create_output(&host.device, src.size());
    let teal_gpu = Arc::new(GpuLut::upload(&host.device, &host.queue, &teal()));
    let shaped_gpu = Arc::new(GpuLut::upload(&host.device, &host.queue, &shaped()));
    let runs = [
        Look {
            first: Some((Arc::clone(&teal_gpu), 0)),
            second: None,
            amount: 1.0,
            skin_protect: 0.6,
            skin_scope: 0,
            mask: None,
        },
        Look {
            first: Some((Arc::clone(&shaped_gpu), 1)),
            second: Some((Arc::clone(&teal_gpu), 2)),
            amount: 1.4,
            skin_protect: 0.4,
            skin_scope: 0,
            mask: None,
        },
    ];
    for look in &runs {
        let mut enc_ref = host
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let expected_tex =
            host.mega
                .encode(&host.device, &mut enc_ref, &src, None, None, Some(look));
        host.queue.submit([enc_ref.finish()]);
        let expected = read_f16(&host.device, &host.queue, &expected_tex);

        let mut enc_reused = host
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        host.mega.encode_into(
            &host.device,
            &mut enc_reused,
            &src,
            &dst,
            None,
            None,
            Some(look),
        );
        host.queue.submit([enc_reused.finish()]);
        let got = read_f16(&host.device, &host.queue, &dst);

        assert_eq!(got, expected);
    }
}
