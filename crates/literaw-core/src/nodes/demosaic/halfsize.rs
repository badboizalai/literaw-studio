//! SPEC-P03 T-P03-06 — half-size superpixel CPU (REQ-P03-06, AC-P03-09, plan §3.6).
//! Bayer: khối 2×2 gốc chẵn → ⌊W/2⌋×⌊H/2⌋. X-Trans: khối 3×3 bắt đầu tại pha `(py,px)` do
//! `halfsize_phase` chọn (mỗi khối 5G/2R/2B); số khối = ⌊(W−px)/3⌋×⌊(H−py)/3⌋ để khối không vượt biên.
//! Không nội suy.

use super::markesteijn::halfsize_phase;
use super::normalize::NormMosaic;
use super::pad::Cfa;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum HalfSizeError {
    #[error("cfa is not a valid Bayer 2x2 or X-Trans 6x6 pattern for half-size")]
    UnsupportedCfa,
    #[error("mosaic buffer too small: expected at least {expected}, got {got}")]
    BufferTooSmall { expected: usize, got: usize },
}

/// Ảnh half-size tuyến tính: `rgb.len() == width * height`, theo hàng.
#[derive(Debug, Clone, PartialEq)]
pub struct HalfSize {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<[f32; 3]>,
}

/// Half-size CPU (REQ-P03-06). Mỗi kênh = trung bình các mẫu cùng màu trong khối.
///
/// # Errors
/// `UnsupportedCfa` nếu `cfa == None` hoặc X-Trans sai pattern; `BufferTooSmall` nếu `data` ngắn hơn `W·H`.
pub fn halfsize_cpu(m: &NormMosaic<'_>) -> Result<HalfSize, HalfSizeError> {
    let (step, phase_y, phase_x) = match m.cfa {
        Cfa::Bayer(_) => (2u32, 0u32, 0u32),
        Cfa::XTrans(pat) => {
            let (py, px) = halfsize_phase(pat).ok_or(HalfSizeError::UnsupportedCfa)?;
            (3, u32::from(py), u32::from(px))
        }
        Cfa::None => return Err(HalfSizeError::UnsupportedCfa),
    };
    let (width, height) = (m.width, m.height);
    let expected = width as usize * height as usize;
    if m.data.len() < expected {
        return Err(HalfSizeError::BufferTooSmall {
            expected,
            got: m.data.len(),
        });
    }
    let (sw, sh) = (
        width.saturating_sub(phase_x) / step,
        height.saturating_sub(phase_y) / step,
    );
    let mut rgb = Vec::with_capacity(sw as usize * sh as usize);
    for oy in 0..sh {
        for ox in 0..sw {
            let mut sum = [0.0f32; 3];
            let mut cnt = [0u8; 3];
            for dy in 0..step {
                for dx in 0..step {
                    let col = phase_x + ox * step + dx;
                    let row = phase_y + oy * step + dy;
                    let ch = usize::from(m.cfa.color_at(row, col));
                    sum[ch] += m.data[row as usize * width as usize + col as usize];
                    cnt[ch] += 1;
                }
            }
            rgb.push(std::array::from_fn(|ch| sum[ch] / f32::from(cnt[ch])));
        }
    }
    Ok(HalfSize {
        width: sw,
        height: sh,
        rgb,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FUJI: [[u8; 6]; 6] = [
        [1, 2, 1, 1, 0, 1],
        [0, 1, 0, 2, 1, 2],
        [1, 2, 1, 1, 0, 1],
        [1, 0, 1, 1, 2, 1],
        [2, 1, 2, 0, 1, 0],
        [1, 0, 1, 1, 2, 1],
    ];
    const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);

    fn mosaic<'a>(data: &'a [f32], w: u32, h: u32, cfa: &'a Cfa) -> NormMosaic<'a> {
        NormMosaic {
            data,
            width: w,
            height: h,
            cfa,
            wb_ref: [1.0; 3],
        }
    }

    // TC-UNIT-DEMOS-008: X-Trans — với mọi cảm biến FUJI dịch 36 pha: pha được chọn có mọi khối 3×3
    // đúng 5G/2R/2B; mẫu R/G/B mang giá trị riêng nên đầu ra phải đúng kênh, đúng số khối.
    #[test]
    fn xtrans_every_phase_has_5g_2r_2b_blocks() {
        let (w, h) = (13u32, 14u32);
        for dy in 0..6 {
            for dx in 0..6 {
                let sensor = Cfa::XTrans(FUJI).shifted(dy, dx);
                let Cfa::XTrans(pat) = sensor else {
                    unreachable!()
                };
                let (py, px) = halfsize_phase(&pat).expect("pattern hợp lệ phải có pha");
                let (py, px) = (u32::from(py), u32::from(px));
                for oy in 0..(h - py) / 3 {
                    for ox in 0..(w - px) / 3 {
                        let mut n = [0u32; 3];
                        for y in 0..3 {
                            for x in 0..3 {
                                let c = sensor.color_at(py + oy * 3 + y, px + ox * 3 + x);
                                n[usize::from(c)] += 1;
                            }
                        }
                        assert_eq!(
                            n,
                            [2, 5, 2],
                            "dịch ({dy},{dx}) pha ({py},{px}) khối ({ox},{oy})"
                        );
                    }
                }
                let data: Vec<f32> = (0..w * h)
                    .map(|i| {
                        let (x, y) = (i % w, i / w);
                        [1.0, 2.0, 4.0][usize::from(sensor.color_at(y, x))]
                    })
                    .collect();
                let out = halfsize_cpu(&mosaic(&data, w, h, &sensor)).expect("hợp lệ");
                assert_eq!(
                    (out.width, out.height),
                    ((w - px) / 3, (h - py) / 3),
                    "dịch ({dy},{dx})"
                );
                let near = |p: &[f32; 3]| {
                    p.iter()
                        .zip([1.0f32, 2.0, 4.0])
                        .all(|(a, b)| (a - b).abs() < 1e-6)
                };
                assert!(out.rgb.iter().all(near));
            }
        }
    }

    // TC-UNIT-DEMOS-008: sai pattern X-Trans (không có pha 5/2/2) và CFA None → Err.
    #[test]
    fn invalid_pattern_is_err() {
        let data = vec![0.5f32; 36];
        let bad = Cfa::XTrans([[1u8; 6]; 6]);
        assert_eq!(
            halfsize_cpu(&mosaic(&data, 6, 6, &bad)).map(|_| ()),
            Err(HalfSizeError::UnsupportedCfa)
        );
        assert_eq!(
            halfsize_cpu(&mosaic(&data, 6, 6, &Cfa::None)).map(|_| ()),
            Err(HalfSizeError::UnsupportedCfa)
        );
    }

    // Bayer 2×2: R = mẫu đơn, G = ½(G1+G2), B = mẫu đơn; ⌊W/2⌋×⌊H/2⌋ (lẻ bỏ cột/hàng cuối).
    #[test]
    fn bayer_block_average_and_floor_size() {
        // hàng 0: R=1 G=2 R=3 G=4 R=5 ; hàng 1: G=6 B=7 G=8 B=9 G=10 (W=5, H=2)
        let data = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
        let out = halfsize_cpu(&mosaic(&data, 5, 2, &RGGB)).expect("hợp lệ");
        assert_eq!((out.width, out.height), (2, 1));
        assert_eq!(out.rgb, vec![[1.0, 4.0, 7.0], [3.0, 6.0, 9.0]]);
    }

    // TC-UNIT-DEMOS-008 (shader): halfsize.wgsl hợp lệ qua naga, có entry superpixel2/superpixel3.
    #[test]
    fn halfsize_wgsl_validates_with_naga() {
        let src = format!(
            "{}\n{}\n",
            include_str!("../../../../literaw-gpu/shaders/demosaic/common.wgsl"),
            include_str!("../../../../literaw-gpu/shaders/demosaic/halfsize.wgsl"),
        );
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| {
            panic!("halfsize.wgsl không parse được: {}", e.emit_to_string(&src))
        });
        let flags = naga::valid::ValidationFlags::all();
        if let Err(err) =
            naga::valid::Validator::new(flags, naga::valid::Capabilities::empty()).validate(&module)
        {
            panic!("halfsize.wgsl không validate: {err}");
        }
        for name in ["superpixel2", "superpixel3"] {
            let ep = module
                .entry_points
                .iter()
                .find(|e| e.name == name)
                .unwrap_or_else(|| panic!("thiếu entry point {name}"));
            assert_eq!(ep.stage, naga::ShaderStage::Compute);
            assert_eq!(ep.workgroup_size, [16, 16, 1]);
        }
    }

    #[test]
    fn short_buffer_is_err() {
        let data = [0.0f32; 3];
        assert_eq!(
            halfsize_cpu(&mosaic(&data, 2, 2, &RGGB)).map(|_| ()),
            Err(HalfSizeError::BufferTooSmall {
                expected: 4,
                got: 3
            })
        );
    }
}
