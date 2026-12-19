//! SPEC-P07 T-P07-01 — kiểu HSL 8 dải (N11) và layout uniform `HslParamsGpu`
//! khớp `literaw-gpu/shaders/color/hsl.wgsl` (test naga: TC-UNIT-HSL-006).
use bytemuck::{Pod, Zeroable};

use crate::params::Hsl;

pub mod bands;

/// Uniform HSL (N11) — `#[repr(C)]`, 224 byte.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct HslParamsGpu {
    pub centers: [[f32; 4]; 2],
    pub gap_pos: [[f32; 4]; 2],
    pub gap_neg: [[f32; 4]; 2],
    pub hue: [[f32; 4]; 2],
    pub sat: [[f32; 4]; 2],
    pub lum: [[f32; 4]; 2],
    pub consts: [f32; 4],
    pub vibsat: [f32; 4],
}
const _: () = assert!(core::mem::size_of::<HslParamsGpu>() == 224);

/// Tham số HSL đã giải mã theo thứ tự dải (red, orange, yellow, green, aqua, blue, purple, magenta).
/// Giá trị giữ nguyên thang người dùng (i16), chuyển đổi sang đơn vị GPU ở task sau.
#[derive(Debug, Clone, PartialEq)]
pub struct HslResolved {
    pub h: [f64; 8],
    pub s: [f64; 8],
    pub l: [f64; 8],
    pub vibrance: f64,
    pub saturation: f64,
}

impl HslResolved {
    #[must_use]
    pub fn from_params(hsl: &Hsl, vibrance: i16, saturation: i16) -> Self {
        let bands = [
            &hsl.red,
            &hsl.orange,
            &hsl.yellow,
            &hsl.green,
            &hsl.aqua,
            &hsl.blue,
            &hsl.purple,
            &hsl.magenta,
        ];
        Self {
            h: bands.map(|b| f64::from(b.h)),
            s: bands.map(|b| f64::from(b.s)),
            l: bands.map(|b| f64::from(b.l)),
            vibrance: f64::from(vibrance),
            saturation: f64::from(saturation),
        }
    }

    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.h
            .iter()
            .chain(&self.s)
            .chain(&self.l)
            .all(|v| *v == 0.0)
            && self.vibrance == 0.0
            && self.saturation == 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-HSL-006: is_identity đúng cho params mặc định
    #[test]
    fn default_hsl_is_identity() {
        assert!(HslResolved::from_params(&Hsl::default(), 0, 0).is_identity());
        let moved = Hsl {
            red: crate::params::HslBand {
                h: 10,
                ..Default::default()
            },
            ..Hsl::default()
        };
        assert!(!HslResolved::from_params(&moved, 0, 0).is_identity());
    }

    // TC-UNIT-HSL-006: GPU uniform 224 B
    #[test]
    fn gpu_uniform_is_224_bytes() {
        assert_eq!(bytemuck::bytes_of(&HslParamsGpu::zeroed()).len(), 224);
    }
}
