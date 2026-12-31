//! SPEC-P05 T-P05-01 — kiểu hợp đồng Presence (N10), SkinBand và VibSatConsts,
//! cùng layout uniform `PresenceParamsGpu` khớp `literaw-gpu/shaders/presence/common.wgsl`.
mod clarity;
pub mod dehaze;
mod node;
pub(super) mod texture;

pub use dehaze::{DehazeCache, DehazeCacheStats, DehazePrepared};
pub use node::PresenceNode;
pub(crate) use node::PresencePrepared;

use crate::params::Presence;
use bytemuck::{Pod, Zeroable};

/// Hằng số Presence (plan §5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresenceConsts {
    pub tex_sigma1_rel: f32,
    pub tex_ratio: f32,
    pub tex_edge_tau: f32,
    pub tex_pos_gain: f32,
    pub clar_r_rel: f32,
    pub clar_eps: f32,
    pub clar_mid_sigma: f32,
    pub clar_gain: f32,
    pub haze_patch_rel: f32,
    pub haze_refine_r_rel: f32,
    pub haze_eps: f32,
    pub haze_omega: f32,
    pub haze_t0: f32,
    pub haze_neg_veil: f32,
    pub haze_top_frac: f32,
    pub haze_norm_pct: f32,
    /// Luminance percentile of a coarse cell taken as its veil (CHG-0076 §4.4: p5–p10).
    pub haze_veil_pct: f32,
    pub skin_protect_factor: f32,
    pub gain_clamp_log2: f32,
}

pub const PRESENCE_CONSTS_V1: PresenceConsts = PresenceConsts {
    tex_sigma1_rel: 0.0002,
    tex_ratio: 4.0,
    tex_edge_tau: 0.25,
    tex_pos_gain: 1.5,
    clar_r_rel: 0.025,
    clar_eps: 0.25,
    clar_mid_sigma: 2.5,
    clar_gain: 0.8,
    haze_patch_rel: 0.0075,
    haze_refine_r_rel: 0.02,
    haze_eps: 1e-3,
    haze_omega: 0.95,
    haze_t0: 0.1,
    haze_neg_veil: 0.5,
    haze_top_frac: 0.001,
    haze_norm_pct: 99.5,
    haze_veil_pct: 5.0,
    skin_protect_factor: 0.5,
    gain_clamp_log2: 4.0,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresenceResolved {
    pub k_tex: f32,
    pub k_clar: f32,
    pub dehaze: f32,
    pub skin_protect: bool,
}

impl PresenceResolved {
    #[must_use]
    pub fn from_params(p: &Presence, k: &PresenceConsts) -> Self {
        let tex_norm = f32::from(p.texture) / 100.0;
        let k_tex = if p.texture >= 0 {
            tex_norm * k.tex_pos_gain
        } else {
            tex_norm
        };
        Self {
            k_tex,
            k_clar: (f32::from(p.clarity) / 100.0) * k.clar_gain,
            dehaze: f32::from(p.dehaze) / 100.0,
            skin_protect: p.skin_protect,
        }
    }

    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.k_tex == 0.0 && self.k_clar == 0.0 && self.dehaze == 0.0
    }
}

/// Thống kê dehaze theo ảnh (L3), cache theo input key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HazeStats {
    pub norm_s: f32,
    pub atmos: [f32; 3],
}

/// Band da Oklab provisional (Q-P05-09, IMP-COL-008 hiệu chỉnh).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinBand {
    pub h_center_deg: f32,
    pub h_core: f32,
    pub h_edge: f32,
    pub c_lo: (f32, f32),
    pub c_hi: (f32, f32),
    pub l_lo: (f32, f32),
    pub l_hi: (f32, f32),
}

pub const SKIN_BAND_V1: SkinBand = SkinBand {
    h_center_deg: 58.0,
    h_core: 14.0,
    h_edge: 34.0,
    c_lo: (0.015, 0.03),
    c_hi: (0.16, 0.22),
    l_lo: (0.25, 0.35),
    l_hi: (1.1, 1.3),
};

/// Hằng số Vibrance / Saturation (plan §6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VibSatConsts {
    pub c_ref: f32,
    pub vib_pow: f32,
    pub vib_skin_protect: f32,
}

pub const VIBSAT_CONSTS_V1: VibSatConsts = VibSatConsts {
    c_ref: 0.25,
    vib_pow: 1.5,
    vib_skin_protect: 0.8,
};

/// Uniform Presence (N10) — `#[repr(C)]`, 160 byte (xem `shaders/presence/common.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct PresenceParamsGpu {
    pub k: [f32; 4],
    pub tex: [f32; 4],
    pub clar: [f32; 4],
    pub haze: [f32; 4],
    pub atmos: [f32; 4],
    pub skin: [f32; 4],
    pub skin_c: [f32; 4],
    pub skin_l: [f32; 4],
    pub grid: [f32; 4],
    pub roi: [u32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    // TC-UNIT-TONE-005: size_of PresenceParams 160 + Pod/Zeroable
    #[test]
    fn uniform_sizes() {
        assert_eq!(size_of::<PresenceParamsGpu>(), 160);
        assert_eq!(bytemuck::bytes_of(&PresenceParamsGpu::zeroed()).len(), 160);
    }

    // TC-UNIT-TONE-005: offset Rust khớp offset naga reflect từ presence/common.wgsl
    #[test]
    fn uniform_offsets_match_naga() {
        let src = format!(
            "{}\n@group(0) @binding(0) var<uniform> PP : PresenceParams;\n",
            include_str!("../../../literaw-gpu/shaders/presence/common.wgsl")
        );
        let Ok(module) = naga::front::wgsl::parse_str(&src) else {
            panic!("presence/common.wgsl không parse được");
        };
        let flags = naga::valid::ValidationFlags::all();
        if naga::valid::Validator::new(flags, naga::valid::Capabilities::empty())
            .validate(&module)
            .is_err()
        {
            panic!("presence/common.wgsl không validate");
        }
        let pp = [
            ("k", offset_of!(PresenceParamsGpu, k)),
            ("tex", offset_of!(PresenceParamsGpu, tex)),
            ("clar", offset_of!(PresenceParamsGpu, clar)),
            ("haze", offset_of!(PresenceParamsGpu, haze)),
            ("atmos", offset_of!(PresenceParamsGpu, atmos)),
            ("skin", offset_of!(PresenceParamsGpu, skin)),
            ("skin_c", offset_of!(PresenceParamsGpu, skin_c)),
            ("skin_l", offset_of!(PresenceParamsGpu, skin_l)),
            ("grid", offset_of!(PresenceParamsGpu, grid)),
            ("roi", offset_of!(PresenceParamsGpu, roi)),
        ];
        check_struct(
            &module,
            "PresenceParams",
            size_of::<PresenceParamsGpu>(),
            &pp,
        );
    }

    // TC-UNIT-TONE-005: is_identity đúng cho params mặc định (REQ-P05-21)
    #[test]
    fn default_presence_is_identity() {
        let r = PresenceResolved::from_params(&Presence::default(), &PRESENCE_CONSTS_V1);
        assert!(r.is_identity());

        let r2 = PresenceResolved::from_params(
            &Presence {
                clarity: 25,
                ..Presence::default()
            },
            &PRESENCE_CONSTS_V1,
        );
        assert!(!r2.is_identity());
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
