//! SPEC-P03 T-P03-09: `finalize.wgsl` khớp `finalize_px` (REQ-P03-02).

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

mod demosaic_util;

use demosaic_util::{ALGO, WHITE, full, gpu, params, raw};
use literaw_core::nodes::demosaic::finalize_px;
use literaw_core::nodes::demosaic::normalize::{NormMosaic, normalize_tile_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::tile::TilePlan;
use literaw_gpu::nodes::demosaic::{Finalize, Normalize, Rcd};

const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);

/// binary16 → f32 cho giá trị hữu hạn không âm.
fn f16(v: u16) -> f32 {
    let (e, m) = (i32::from(v >> 10), f32::from(v & 0x3ff));
    if e == 0 {
        m * 2f32.powi(-24)
    } else {
        (1.0 + m / 1024.0) * 2f32.powi(e - 15)
    }
}

fn read_f16(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture) -> Vec<f32> {
    let used = tex.width() * 8;
    let row = used.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row) * u64::from(tex.height()),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        tex.size(),
    );
    queue.submit([enc.finish()]);
    buf.slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let view = buf.slice(..).get_mapped_range().expect("mapped");
    view.chunks_exact(row as usize)
        .flat_map(|r| bytemuck::cast_slice::<u8, u16>(&r[..used as usize]))
        .map(|&v| f16(v))
        .collect()
}

#[test]
fn finalize_gpu_matches_cpu() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP finalize_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let n = 96u32;
    // Nhiễu giả ngẫu nhiên, khoảng 1/8 mẫu chạm mức trắng.
    let mosaic: Vec<u16> = (0..n * n)
        .map(|i| {
            let h = i.wrapping_mul(2_654_435_761) >> 16;
            if h % 8 == 0 {
                WHITE as u16
            } else {
                1024 + (h % 14_000) as u16
            }
        })
        .collect();
    let raw = raw(&mosaic, n, &RGGB);
    let tile = TilePlan::new(n, n, full(n), 0, 8, &RGGB).tiles[0];
    let p = params(&raw, &tile);

    let (n01, rcd, fin) = (
        Normalize::new(&device),
        Rcd::new(&device),
        Finalize::new(&device),
    );
    let tex = n01
        .upload(&device, &queue, &mosaic, (n, n))
        .expect("upload");
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let norm = n01.encode(&device, &mut enc, &tex, &p).expect("n01");
    let rgb = rcd
        .encode(&device, &mut enc, &norm, &p, &ALGO)
        .expect("rcd");
    let out = fin
        .encode(&device, &mut enc, &rgb, &norm, &p, &ALGO)
        .expect("finalize");
    queue.submit([enc.finish()]);

    let got = read_f16(&device, &queue, &out);
    let rgb = demosaic_util::readback(&device, &queue, &rgb);
    let data = normalize_tile_cpu(&raw, &tile).expect("n01 cpu");
    let [tw, _] = tile.padded_extent();
    let cfa = RGGB;
    let m = NormMosaic {
        data: &data,
        width: tw,
        height: tw,
        cfa: &cfa,
        wb_ref: raw.wb_ref,
    };
    let mut clipped = 0;
    for y in 8..8 + n {
        for x in 8..8 + n {
            let at = ((y * tw + x) * 4) as usize;
            let src = [rgb[at], rgb[at + 1], rgb[at + 2]];
            let want = finalize_px(src, &m, x as i32 - 1, y as i32 - 1, 3);
            assert_eq!(
                got[at + 3].to_bits(),
                want[3].to_bits(),
                "clip bits @({x},{y})"
            );
            clipped += u32::from(want[3] > 0.0);
            for c in 0..3 {
                let tol = want[c].abs() * 1e-3 + 1e-4;
                assert!(
                    (got[at + c] - want[c]).abs() <= tol,
                    "@({x},{y}) c{c}: {} {}",
                    got[at + c],
                    want[c]
                );
            }
        }
    }
    assert!(clipped > 0);
}
