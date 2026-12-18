//! SPEC-P05 T-P05-01 — kiểu hợp đồng Exposure (N07) và Highlight Reconstruction (giai đoạn H),
//! cùng layout uniform `HlParamsGpu` khớp `literaw-gpu/shaders/hl/common.wgsl`.
use crate::params::Exposure;
use bytemuck::{Pod, Zeroable};

/// Bù EV cơ sở từ 4 nguồn (REQ-P05-08).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BaseEv {
    pub dng_baseline: f32,
    pub dcp_offset: f32,
    pub profile_offset: f32,
    pub camera_table: f32,
}

impl BaseEv {
    #[must_use]
    pub fn total(&self) -> f32 {
        self.dng_baseline + self.dcp_offset + self.profile_offset + self.camera_table
    }
}

/// Kết quả giải Exposure (N07, fused vào `color_base`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureResolved {
    pub gain: f32,
    pub base_ev: BaseEv,
}

impl ExposureResolved {
    #[must_use]
    pub fn from_params(p: &Exposure, base: BaseEv) -> Self {
        Self {
            gain: 2.0_f32.powf(p.ev + base.total()),
            base_ev: base,
        }
    }

    /// Trả về `true` nếu `gain == 1.0` (ev + base_ev == 0, REQ-P05-21).
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.gain.to_bits() == 1.0_f32.to_bits()
    }
}

/// Hằng số Highlight reconstruction (plan §3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HlConsts {
    pub ring_lo: f32,
    pub ring_hi: f32,
    pub blend_lo: f32,
    pub max_gain: f32,
}

pub const HL_CONSTS_V1: HlConsts = HlConsts {
    ring_lo: 0.25,
    ring_hi: 0.9,
    blend_lo: 0.95,
    max_gain: 8.0,
};

/// Uniform Highlight reconstruction — `#[repr(C)]`, 64 byte (xem `shaders/hl/common.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct HlParamsGpu {
    pub clip_level: [f32; 4],
    pub ring: [f32; 4],
    pub field_size: [u32; 4],
    pub roi_origin: [u32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    // TC-UNIT-TONE-005: size_of HlParams 64 + Pod/Zeroable
    #[test]
    fn uniform_sizes() {
        assert_eq!(size_of::<HlParamsGpu>(), 64);
        assert_eq!(bytemuck::bytes_of(&HlParamsGpu::zeroed()).len(), 64);
    }

    // TC-UNIT-TONE-005: offset Rust khớp offset naga reflect từ hl/common.wgsl
    #[test]
    fn uniform_offsets_match_naga() {
        let src = format!(
            "{}\n@group(0) @binding(0) var<uniform> HP : HlParams;\n",
            include_str!("../../../literaw-gpu/shaders/hl/common.wgsl")
        );
        let Ok(module) = naga::front::wgsl::parse_str(&src) else {
            panic!("hl/common.wgsl không parse được");
        };
        let flags = naga::valid::ValidationFlags::all();
        if naga::valid::Validator::new(flags, naga::valid::Capabilities::empty())
            .validate(&module)
            .is_err()
        {
            panic!("hl/common.wgsl không validate");
        }
        let hl = [
            ("clip_level", offset_of!(HlParamsGpu, clip_level)),
            ("ring", offset_of!(HlParamsGpu, ring)),
            ("field_size", offset_of!(HlParamsGpu, field_size)),
            ("roi_origin", offset_of!(HlParamsGpu, roi_origin)),
        ];
        check_struct(&module, "HlParams", size_of::<HlParamsGpu>(), &hl);
    }

    // TC-UNIT-TONE-005: is_identity đúng cho params mặc định (REQ-P05-21)
    #[test]
    fn default_exposure_is_identity() {
        let r = ExposureResolved::from_params(&Exposure::default(), BaseEv::default());
        assert!(r.is_identity());
        assert!((r.gain - 1.0).abs() < 1e-6);

        let r2 = ExposureResolved::from_params(
            &Exposure {
                ev: 1.0,
                ..Exposure::default()
            },
            BaseEv::default(),
        );
        assert!(!r2.is_identity());
        assert!((r2.gain - 2.0).abs() < 1e-6);
    }

    fn check_struct(module: &naga::Module, name: &str, size: usize, expect: &[(&str, usize)]) {
        let found = module
            .types
            .iter()
            .find_map(|(_, t)| match (&t.name, &t.inner) {
                (Some(n), naga::TypeInner::Struct { members, span }) if n == name => {
                    Some((members, *span))
                }
                _ => None,
            });
        let Some((members, span)) = found else {
            panic!("không thấy struct {name}");
        };
        assert_eq!(span as usize, size, "{name} span");
        assert_eq!(members.len(), expect.len(), "{name} số field");
        for (m, (en, eo)) in members.iter().zip(expect) {
            assert_eq!(m.name.as_deref(), Some(*en), "{name} tên field");
            assert_eq!(m.offset as usize, *eo, "{name}.{en} offset");
        }
    }
}
