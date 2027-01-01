//! SPEC-R02 — CPU/GPU parity of the `dark_circle` layer.
#![allow(
    clippy::cast_precision_loss,
    clippy::float_cmp, // untouched pixels must match bit for bit
    clippy::unwrap_used
)]

#[allow(clippy::cast_possible_truncation, clippy::expect_used)]
mod demosaic_util;

use std::sync::mpsc;

use literaw_color::oklab::OklabWork;
use literaw_gpu::nodes::retouch_dark_circle::{
    DarkCircleSample, DarkCircleUniforms, RetouchDarkCircle,
};
use literaw_retouch::skin::dark_circle::apply_dark_circle;
use wgpu::util::DeviceExt;

const SIZE: [u32; 2] = [67, 45];
const REFERENCES: [[f32; 3]; 2] = [[0.70, 0.045, 0.050], [0.62, 0.038, 0.060]];

fn read(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pass: &Pass<'_>,
    amount: u8,
    opacity: f32,
) -> Vec<[f32; 4]> {
    let init = |contents| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        })
    };
    let rgba = init(bytemuck::cast_slice(pass.rgba));
    let samples = init(bytemuck::cast_slice(pass.samples));
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: rgba.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let output = pass.node.encode(
        device,
        &mut encoder,
        &rgba,
        &samples,
        DarkCircleUniforms {
            size: SIZE,
            amount: f32::from(amount) / 100.0,
            opacity,
            references: REFERENCES.map(|[l, a, b]| [l, a, b, 0.0]),
        },
    );
    encoder.copy_buffer_to_buffer(&output, 0, &staging, 0, rgba.size());
    queue.submit([encoder.finish()]);
    let (send, receive) = mpsc::channel();
    staging
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            send.send(result).unwrap();
        });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    receive.recv().unwrap().unwrap();
    bytemuck::cast_slice(&staging.slice(..).get_mapped_range().unwrap()).to_vec()
}

struct Pass<'a> {
    node: &'a RetouchDarkCircle,
    rgba: &'a [[f32; 4]],
    samples: &'a [DarkCircleSample],
}

// TC-UNIT-SKIN-041
#[test]
fn gpu_matches_cpu_and_keeps_untouched_bits() {
    let Some((device, queue)) = demosaic_util::gpu() else {
        eprintln!("SKIP TC-UNIT-SKIN-041: no compute adapter");
        return;
    };
    // Independent pseudo-random fields in [0, 1) cover the cap, brighter pixels and both eyes.
    let noise = |i: u32, k: u32| {
        let mut h = i.wrapping_mul(0x9e37_79b9) ^ k.wrapping_mul(0x85eb_ca6b);
        h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
        h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
        ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
    };
    let (mut rgba, mut samples) = (Vec::new(), Vec::new());
    for i in 0..SIZE[0] * SIZE[1] {
        let n = |k| noise(i, k);
        let level = 0.02 + 0.6 * n(0);
        rgba.push([level * 1.4, level, level * (0.5 + 0.4 * n(1)), n(2)]);
        let alpha = match i % 4 {
            0 => [0.0; 2],
            1 => [n(3), 0.0],
            2 => [0.0, n(3)],
            _ => [n(3), n(4)],
        };
        samples.push(DarkCircleSample {
            low: [0.3 + 0.6 * n(5), 0.08 * n(6), 0.10 * n(7) - 0.02],
            alpha,
            pad: [0.0; 3],
        });
    }
    let low: Vec<_> = samples.iter().map(|s| s.low).collect();
    let alpha: Vec<_> = samples.iter().map(|s| s.alpha).collect();
    let source: Vec<_> = rgba.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
    let work = OklabWork::new().unwrap();
    let node = RetouchDarkCircle::new(&device);
    let pass = Pass {
        node: &node,
        rgba: &rgba,
        samples: &samples,
    };

    let mut worst = 0.0f32;
    for (amount, opacity) in [(30, 1.0), (100, 1.0), (100, 0.35)] {
        let mut expected = source.clone();
        apply_dark_circle(
            &work,
            &mut expected,
            &low,
            &alpha,
            REFERENCES,
            amount,
            opacity,
        );
        assert_ne!(expected, source);
        let got = read(&device, &queue, &pass, amount, opacity);
        for (i, (got, expected)) in got.iter().zip(&expected).enumerate() {
            assert_eq!(got[3], rgba[i][3]);
            if alpha[i] == [0.0; 2] {
                assert_eq!(*got, rgba[i], "pixel {i} must keep its bits");
            }
            for c in 0..3 {
                worst = worst.max((got[c] - expected[c]).abs());
            }
        }
    }
    println!("TC-UNIT-SKIN-041: GPU/CPU max linear error {worst:e}");
    assert!(worst <= 1e-5, "GPU/CPU error {worst}");
    assert_eq!(read(&device, &queue, &pass, 0, 1.0), rgba);
}
