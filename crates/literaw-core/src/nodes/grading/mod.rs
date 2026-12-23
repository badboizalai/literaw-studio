//! SPEC-P07 T-P07-01 — kiểu Color grading 3-way (N12) và layout uniform `GradingParamsGpu`
//! khớp `literaw-gpu/shaders/color/grading.wgsl` (test naga: TC-UNIT-HSL-006).
use bytemuck::{Pod, Zeroable};

use crate::params::Grading;

pub mod masks;

/// Uniform Color grading (N12) — `#[repr(C)]`, 96 byte.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GradingParamsGpu {
    pub tint_sm: [f32; 4],
    pub tint_hg: [f32; 4],
    pub lum: [f32; 4],
    pub masks: [f32; 4],
    pub lp: [f32; 4],
    pub pad: [f32; 4],
}
const _: () = assert!(core::mem::size_of::<GradingParamsGpu>() == 96);

/// Bánh xe màu đã giải mã theo thứ tự (shadows, mids, highlights, global).
/// Giá trị giữ nguyên thang người dùng (i16); chuyển sang tint/lum ở task sau.
#[derive(Debug, Clone, PartialEq)]
pub struct GradingResolved {
    pub s: [f64; 4],
    pub l: [f64; 4],
    pub blending: i16,
    pub balance: i16,
}

impl GradingResolved {
    #[must_use]
    pub fn from_params(g: &Grading) -> Self {
        let wheels = [&g.shadows, &g.mids, &g.highlights, &g.global];
        Self {
            s: wheels.map(|w| f64::from(w.s)),
            l: wheels.map(|w| f64::from(w.l)),
            blending: g.blending,
            balance: g.balance,
        }
    }

    /// Bánh xe không đổi màu/sáng ⇒ không tác động, bất kể blending/balance.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.s.iter().chain(&self.l).all(|v| *v == 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-HSL-006: is_identity đúng cho params mặc định
    #[test]
    fn default_grading_is_identity() {
        assert!(GradingResolved::from_params(&Grading::default()).is_identity());
        let mut g = Grading::default();
        g.mids.s = 20;
        assert!(!GradingResolved::from_params(&g).is_identity());
    }

    // TC-UNIT-HSL-006: GPU uniform 96 B
    #[test]
    fn gpu_uniform_is_96_bytes() {
        assert_eq!(bytemuck::bytes_of(&GradingParamsGpu::zeroed()).len(), 96);
    }
}
