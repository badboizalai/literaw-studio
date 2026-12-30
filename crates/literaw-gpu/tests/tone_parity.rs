//! SPEC-R03 parity against CPU application of the same prepared ROI fields.
#![allow(clippy::cast_possible_truncation, clippy::expect_used)]

#[allow(clippy::cast_precision_loss)]
mod demosaic_util;
#[allow(dead_code)]
#[path = "../../literaw-testkit/src/syn_tone.rs"]
mod syn_tone;

use std::mem::{offset_of, size_of};

use demosaic_util::block_on;

use literaw_color::{
    measure::{Mt0, image_stats},
    oklab::OklabWork,
    skin::protect_weight,
};
use literaw_gpu::nodes::retouch_tone::{
    ChromaSample, EVEN_WGSL, EvenUniforms, LayerInputs, REDNESS_WGSL, RednessUniforms, RetouchTone,
    TONE_WGSL, ToneUniforms,
};
use literaw_retouch::tone::{
    ApplyTo, ChromaBands, EvenPlanes, RednessBands, SkinColorStats, SkinEvenParams,
    SkinRednessParams, SkinToneParams, ToneApplication, ToneCaps, TonePreset, ToneSample,
    ToneScope, apply_skin_even, apply_skin_redness, preset_def, redness_gate,
};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use syn_tone::{DEFAULT_SEED, GROUPS_L_STAR, SynTone};
use wgpu::util::DeviceExt;

fn check_layout(shader: &str, name: &str, size: usize, fields: &[(&str, usize)]) {
    let module = naga::front::wgsl::parse_str(shader).expect("R03 WGSL parses");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("R03 WGSL validates");
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some(name))
        .expect("WGSL type");
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("{name} is a WGSL struct");
    };
    assert_eq!(*span as usize, size, "{name}");
    assert_eq!(
        members
            .iter()
            .map(|m| (m.name.as_deref().expect("named member"), m.offset as usize))
            .collect::<Vec<_>>(),
        fields,
        "{name}"
    );
}

macro_rules! layout {
    ($shader:ident, $ty:ident, $($field:ident),+ $(,)?) => {
        check_layout($shader, stringify!($ty), size_of::<$ty>(), &[
            $((stringify!($field), offset_of!($ty, $field))),+
        ]);
    };
}

// TC-INT-SKIN-072
#[test]
fn pass_buffer_layouts_match_wgsl() {
    for shader in [EVEN_WGSL, REDNESS_WGSL] {
        layout!(
            shader,
            ChromaSample,
            fine,
            coarse,
            flush,
            face_alpha,
            body_alpha,
            valid
        );
    }
    layout!(
        EVEN_WGSL,
        EvenUniforms,
        size,
        amount,
        opacity,
        reference,
        keep_flush,
        pad,
        body_shift
    );
    layout!(
        REDNESS_WGSL,
        RednessUniforms,
        size,
        amount,
        opacity,
        sigma_a,
        keep_flush,
        pad
    );
    layout!(
        TONE_WGSL,
        ToneUniforms,
        size,
        amount,
        q90_l,
        preset,
        max_dh_ab,
        min_c_ratio,
        max_c_ratio,
        c_floor_ok
    );
}

fn upload<T: bytemuck::Pod>(device: &wgpu::Device, contents: &[T]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(contents),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    })
}

fn read(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut encoder: wgpu::CommandEncoder,
    buffer: &wgpu::Buffer,
) -> Vec<[f32; 4]> {
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: buffer.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
    queue.submit([encoder.finish()]);
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU completes");
    rx.recv().expect("map callback").expect("map readback");
    bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped bytes")).to_vec()
}

fn rgb([r, g, b, _]: [f32; 4]) -> [f32; 3] {
    [r, g, b]
}

fn compare(
    label: &str,
    mt: &Mt0,
    gpu_input: &[[f32; 4]],
    cpu: &[[f32; 3]],
    gpu: &[[f32; 4]],
    identity: impl Fn(usize) -> bool,
) {
    let mut reference_labs = Vec::new();
    let mut computed_labs = Vec::new();
    assert_eq!(cpu.len(), gpu.len());
    for (i, ((&gpu_input, &cpu), &gpu)) in gpu_input.iter().zip(cpu).zip(gpu).enumerate() {
        assert_eq!(gpu[3].to_bits(), gpu_input[3].to_bits());
        let out = rgb(gpu);
        if identity(i) {
            assert_eq!(
                out.map(f32::to_bits),
                rgb(gpu_input).map(f32::to_bits),
                "{label} pixel {i}"
            );
        } else {
            reference_labs.push(mt.mt1(cpu));
            computed_labs.push(mt.mt1(out));
        }
    }
    assert!(
        reference_labs.len() > 20,
        "{label} must exercise active pixels"
    );
    let stats = image_stats(&reference_labs, &computed_labs, None);
    eprintln!(
        "{label}: ΔE00 p99 = {:.6} ({} active pixels)",
        stats.p99, stats.count
    );
    assert!(stats.p99 <= 0.05, "{label}: {stats:?}");
}

fn chroma_samples(
    fixture: &SynTone,
    fine: &[[f32; 2]],
    coarse: &[[f32; 2]],
    valid: &[bool],
) -> Vec<ChromaSample> {
    (0..fixture.lab.len())
        .map(|i| ChromaSample {
            fine: fine[i],
            coarse: coarse[i],
            flush: fixture.flush[i],
            face_alpha: fixture.face[i],
            body_alpha: fixture.neck[i],
            valid: u32::from(valid[i]),
        })
        .collect()
}

struct LayerOutput {
    cpu: Vec<[f32; 3]>,
    gpu: Vec<[f32; 4]>,
    buffer: wgpu::Buffer,
}

struct Case<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    passes: &'a RetouchTone,
    fixture: SynTone,
    ok: OklabWork,
    mt: Mt0,
    original: LayerOutput,
    lightness: f32,
}

const OPACITY: u8 = 75;

impl Case<'_> {
    fn size(&self) -> [u32; 2] {
        [self.fixture.width, self.fixture.height]
    }

    fn weights(&self, alpha: &[f32], opacity: f32) -> Vec<f32> {
        self.original
            .cpu
            .iter()
            .zip(alpha)
            .map(|(&p, &alpha)| protect_weight(p, Some(alpha)) * opacity)
            .collect()
    }

    fn inputs<'a>(&'a self, input: &'a LayerOutput, samples: &'a wgpu::Buffer) -> LayerInputs<'a> {
        LayerInputs {
            rgba: &input.buffer,
            n15_input: &self.original.buffer,
            samples,
        }
    }

    fn redness(&self) -> LayerOutput {
        let t = &self.fixture;
        let [width, height] = self.size();
        let opacity = f32::from(OPACITY) / 100.0;
        let bands = RednessBands::new(&t.lab, &t.face, width, height, t.face_w);
        let samples = upload(
            self.device,
            &chroma_samples(t, &bands.detail, &bands.base, &bands.valid),
        );
        let cpu_params = SkinRednessParams {
            amount: 100,
            keep_flush: 40,
        };
        let uniforms = RednessUniforms {
            size: self.size(),
            amount: 1.0,
            opacity,
            sigma_a: bands.sigma_a,
            keep_flush: 0.4,
            pad: [0.0; 2],
        };
        let inputs = self.inputs(&self.original, &samples);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        assert_eq!(
            self.passes.redness(
                self.device,
                &mut encoder,
                inputs,
                RednessUniforms {
                    amount: 0.0,
                    ..uniforms
                }
            ),
            self.original.buffer
        );
        let buffer = self
            .passes
            .redness(self.device, &mut encoder, inputs, uniforms);
        let gpu = read(self.device, self.queue, encoder, &buffer);
        let mut cpu = self.original.cpu.clone();
        let face = self.weights(&t.face, opacity);
        apply_skin_redness(&self.ok, &mut cpu, &bands, &t.flush, &face, &cpu_params);
        compare(
            &format!("L* {} redness", self.lightness),
            &self.mt,
            &self.original.gpu,
            &cpu,
            &gpu,
            |i| {
                !bands.valid[i]
                    || face[i] == 0.0
                    || redness_gate(
                        bands.base[i],
                        bands.detail[i],
                        bands.sigma_a,
                        t.flush[i],
                        cpu_params.keep_flush,
                    ) == 0.0
                    || self.ok.from_work(self.original.cpu[i].map(f64::from))[1]
                        <= f64::from(bands.base[i][0])
            },
        );
        LayerOutput { cpu, gpu, buffer }
    }

    fn even(&self, after_red: &LayerOutput) -> (LayerOutput, f32) {
        let t = &self.fixture;
        let [width, height] = self.size();
        let opacity = f32::from(OPACITY) / 100.0;
        let lab: Vec<_> = after_red
            .cpu
            .iter()
            .map(|p| self.ok.from_work(p.map(f64::from)).map(|v| v as f32))
            .collect();
        let bands = ChromaBands::new(&lab, &t.face, width, height, t.face_w);
        let patches: Vec<_> = (0..t.lab.len())
            .map(|i| t.regions[..3].iter().any(|p| p[i]))
            .collect();
        let stats =
            SkinColorStats::measure("synthetic", &lab, &t.face, &bands, &patches, Some(&t.neck))
                .expect("face chroma reference");
        let [neck_l, neck_a, neck_b] = stats.neck.expect("neck chroma reference");
        let samples = upload(
            self.device,
            &chroma_samples(t, &bands.fine, &bands.coarse, &bands.valid),
        );
        let cpu_params = SkinEvenParams {
            amount: 70,
            keep_flush: 40,
            body_match: 100,
        };
        let uniforms = EvenUniforms {
            size: self.size(),
            amount: 0.7,
            opacity,
            reference: [stats.a_r, stats.b_r],
            keep_flush: 0.4,
            pad: 0.0,
            body_shift: [
                (stats.l_face_med - neck_l).clamp(-0.04, 0.04),
                stats.a_r - neck_a,
                stats.b_r - neck_b,
                0.0,
            ],
        };
        let inputs = self.inputs(after_red, &samples);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        assert_eq!(
            self.passes.even(
                self.device,
                &mut encoder,
                inputs,
                EvenUniforms {
                    opacity: 0.0,
                    ..uniforms
                }
            ),
            after_red.buffer
        );
        let buffer = self
            .passes
            .even(self.device, &mut encoder, inputs, uniforms);
        let gpu = read(self.device, self.queue, encoder, &buffer);
        let mut cpu = after_red.cpu.clone();
        let face = self.weights(&t.face, opacity);
        let body = self.weights(&t.neck, opacity);
        let planes = EvenPlanes {
            bands: &bands,
            flush: &t.flush,
            face: &face,
            body: Some(&body),
        };
        apply_skin_even(&self.ok, &mut cpu, &planes, &stats, &cpu_params);
        compare(
            &format!("L* {} even + body match", self.lightness),
            &self.mt,
            &after_red.gpu,
            &cpu,
            &gpu,
            |i| (!bands.valid[i] || face[i] == 0.0) && body[i] == 0.0,
        );
        (LayerOutput { cpu, gpu, buffer }, stats.q90_l)
    }

    fn tone(&self, after_even: &LayerOutput, q90_l: f32) {
        let t = &self.fixture;
        let alpha: Vec<_> = t
            .face
            .iter()
            .zip(&t.body)
            .map(|(&face, &body)| face.max(body))
            .collect();
        let weight = self.weights(&alpha, 1.0);
        let samples = upload(self.device, &alpha);
        let inputs = self.inputs(after_even, &samples);
        let roi = [&t.face, &t.neck].map(|plane| {
            (0..plane.len())
                .filter(|&i| plane[i] > 0.0)
                .step_by(16)
                .map(|i| ToneSample {
                    pixel: after_even.cpu[i],
                    weight: weight[i],
                    alpha: plane[i],
                })
                .collect::<Vec<_>>()
        });
        let caps = ToneCaps::new(4.0);
        for preset in [
            TonePreset::Keep,
            TonePreset::CoolWhite,
            TonePreset::WarmWhite,
            TonePreset::Cream,
            TonePreset::Honey,
        ] {
            let row = preset_def(preset);
            let cpu = ToneApplication::prepare(
                &SkinToneParams {
                    preset,
                    amount: 100,
                    apply_to: ApplyTo::AllSkin,
                },
                true,
                OPACITY,
                ToneScope::AllSkin,
                [&roi[0], &roi[1]],
                q90_l,
                caps,
            )
            .expect("measured effective preset Amount");
            let uniforms = ToneUniforms {
                size: self.size(),
                amount: cpu.amount(),
                q90_l,
                preset: [row.dl_x100, row.dh_deg, row.kappa, row.highlight_soft],
                max_dh_ab: caps.max_dh_ab,
                min_c_ratio: caps.c_ratio.0,
                max_c_ratio: caps.c_ratio.1,
                c_floor_ok: caps.c_floor_ok,
            };
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let buffer = self
                .passes
                .tone(self.device, &mut encoder, inputs, uniforms);
            if preset == TonePreset::Keep {
                assert_eq!(buffer, after_even.buffer);
                continue;
            }
            let gpu = read(self.device, self.queue, encoder, &buffer);
            let expected: Vec<_> = after_even
                .cpu
                .iter()
                .zip(&weight)
                .map(|(&p, &w)| cpu.apply(p, w))
                .collect();
            compare(
                &format!("L* {} {preset:?}", self.lightness),
                &self.mt,
                &after_even.gpu,
                &expected,
                &gpu,
                |i| weight[i] == 0.0,
            );
        }
    }
}

fn check_passes(device: &wgpu::Device, queue: &wgpu::Queue, passes: &RetouchTone, group: usize) {
    let fixture = syn_tone::syn_tone(group, 48, DEFAULT_SEED);
    let ok = OklabWork::new().expect("Oklab transform");
    let mt = Mt0::new().expect("Lab D50 transform");
    let cpu: Vec<_> = fixture
        .lab
        .iter()
        .map(|p| ok.to_work(p.map(f64::from)).map(|v| v as f32))
        .collect();
    let gpu: Vec<_> = cpu.iter().map(|&[r, g, b]| [r, g, b, -0.0]).collect();
    let buffer = upload(device, &gpu);
    let case = Case {
        device,
        queue,
        passes,
        fixture,
        ok,
        mt,
        original: LayerOutput { cpu, gpu, buffer },
        lightness: GROUPS_L_STAR[group],
    };
    let after_red = case.redness();
    let (after_even, q90_l) = case.even(&after_red);
    case.tone(&after_even, q90_l);
}

// TC-INT-SKIN-072
#[test]
fn redness_even_and_tone_match_cpu_and_keep_zero_corrections() {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::PRIMARY;
    let instance = wgpu::Instance::new(desc.with_env());
    let adapters = block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
    #[cfg(windows)]
    let adapters = {
        let mut adapters = adapters;
        if !adapters.iter().any(|adapter| {
            let info = adapter.get_info();
            info.backend == wgpu::Backend::Dx12 && info.device_type == wgpu::DeviceType::Cpu
        }) && let Ok(warp) = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            force_fallback_adapter: true,
            ..Default::default()
        })) && warp.get_info().backend == wgpu::Backend::Dx12
        {
            adapters.push(warp);
        }
        adapters
    };
    if adapters.is_empty() {
        eprintln!("SKIP TC-INT-SKIN-072: no compute adapter");
    }
    for adapter in adapters {
        eprintln!("TC-INT-SKIN-072 adapter: {:?}", adapter.get_info());
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("R03 compute device");
        let passes = RetouchTone::new(&device);
        for group in 0..GROUPS_L_STAR.len() {
            check_passes(&device, &queue, &passes, group);
        }
    }
}
