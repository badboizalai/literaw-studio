//! SPEC-P05 T-P05-01 — kiểu hợp đồng Tone vùng (N08), Auto Tone v0,
//! cùng layout uniform `ToneParamsGpu` khớp `literaw-gpu/shaders/tone/common.wgsl`.
use crate::graph::cache::CacheKey;
use crate::params::{Tone, ToneMethod};
use bytemuck::{Pod, Zeroable};

mod bilateral;
#[cfg(feature = "patent-review-filters")]
pub mod guided;
#[cfg(feature = "patent-review-filters")]
pub mod llf;
pub mod map;
pub mod node;
pub use map::{LOG_LUM_FLOOR, apply_gain, contrast_phi, log_lum, smoothstep, tone_gain};
pub use node::ToneNode;

pub const GREY: f32 = 0.1845;
pub const Y_REC2020: [f32; 3] = [0.2627, 0.6780, 0.0593];

/// Hằng số Tone vùng (plan §4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneConsts {
    pub amp_h: f32,
    pub amp_s: f32,
    pub amp_w: f32,
    pub amp_b: f32,
    pub kappa_max: f32,
    pub w_h: (f32, f32),
    pub w_s: (f32, f32),
    pub w_w: (f32, f32),
    pub w_b: (f32, f32),
    pub phi: (f32, f32),
    pub gain_clamp_log2: f32,
    pub guided_r_rel: f32,
    pub guided_eps: f32,
    pub llf_k: u32,
    pub llf_sigma_r: f32,
    pub llf_range: (f32, f32),
}

pub const TONE_CONSTS_V1: ToneConsts = ToneConsts {
    amp_h: 1.5,
    amp_s: 2.0,
    amp_w: 1.0,
    amp_b: 1.5,
    kappa_max: 0.5,
    w_h: (-1.0, 3.0),
    w_s: (-5.0, 0.0),
    w_w: (2.0, 7.0),
    w_b: (-8.0, -3.0),
    phi: (2.0, 6.0),
    gain_clamp_log2: 8.0,
    guided_r_rel: 0.015,
    guided_eps: 0.25,
    llf_k: 8,
    llf_sigma_r: 1.0,
    llf_range: (-12.0, 10.0),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToneMethodResolved {
    BilateralGrid,
    /// Chỉ chạy với `patent-review-filters`.
    Guided,
    /// Chỉ chạy với `patent-review-filters`.
    Llf,
}

/// REQ-P05-12 + CHG-0076: `auto` ⇒ `BilateralGrid` ở mọi Quality. Khi `patent-review-filters`
/// tắt, `guided`/`llf` hạ cấp về `BilateralGrid` và `warn` một lần.
#[must_use]
pub fn resolve_method(m: ToneMethod) -> ToneMethodResolved {
    match m {
        ToneMethod::Auto => ToneMethodResolved::BilateralGrid,
        #[cfg(feature = "patent-review-filters")]
        ToneMethod::Guided => ToneMethodResolved::Guided,
        #[cfg(feature = "patent-review-filters")]
        ToneMethod::Llf => ToneMethodResolved::Llf,
        #[cfg(not(feature = "patent-review-filters"))]
        ToneMethod::Guided | ToneMethod::Llf => {
            static WARNED: std::sync::Once = std::sync::Once::new();
            WARNED.call_once(|| {
                tracing::warn!(method = ?m, "tone.method bị tắt, dùng bilateral grid");
            });
            ToneMethodResolved::BilateralGrid
        }
    }
}

/// Khoá cache lưới hệ số N08 (plan §11): `blake3("N08coef" ‖ input_key ‖ level ‖ r_rel ‖ ε ‖ s ‖ method)`.
/// Không phụ thuộc giá trị các slider tone.
#[must_use]
pub fn coef_grid_key(
    input_key_fullframe: &[u8; 32],
    level: u8,
    r_rel: f32,
    eps: f32,
    s: u32,
    method: ToneMethodResolved,
) -> CacheKey {
    let mut h = blake3::Hasher::new();
    h.update(b"N08coef");
    h.update(input_key_fullframe);
    h.update(&[level]);
    h.update(&r_rel.to_le_bytes());
    h.update(&eps.to_le_bytes());
    h.update(&s.to_le_bytes());
    h.update(&[match method {
        ToneMethodResolved::Guided => 0u8,
        ToneMethodResolved::Llf => 1u8,
        ToneMethodResolved::BilateralGrid => 2u8,
    }]);
    CacheKey(*h.finalize().as_bytes())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneResolved {
    pub a_h: f32,
    pub a_s: f32,
    pub a_w: f32,
    pub a_b: f32,
    pub kappa: f32,
    pub method: ToneMethodResolved,
}

impl ToneResolved {
    #[must_use]
    pub fn from_params(t: &Tone, k: &ToneConsts) -> Self {
        Self {
            a_h: (f32::from(t.highlights) / 100.0) * k.amp_h,
            a_s: (f32::from(t.shadows) / 100.0) * k.amp_s,
            a_w: (f32::from(t.whites) / 100.0) * k.amp_w,
            a_b: (f32::from(t.blacks) / 100.0) * k.amp_b,
            kappa: (f32::from(t.contrast) / 100.0) * k.kappa_max,
            method: resolve_method(t.method),
        }
    }

    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.a_h == 0.0
            && self.a_s == 0.0
            && self.a_w == 0.0
            && self.a_b == 0.0
            && self.kappa == 0.0
    }
}

/// Hằng số Auto tone v0 (plan §8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoToneConsts {
    pub key_gain: f32,
    pub ev_clamp: f32,
    pub center_sigma: f32,
    pub face_weight: f32,
    pub bins: u32,
}

pub const AUTO_TONE_CONSTS_V1: AutoToneConsts = AutoToneConsts {
    key_gain: 0.85,
    ev_clamp: 3.0,
    center_sigma: 0.35,
    face_weight: 3.0,
    bins: 1024,
};

/// Uniform Tone vùng (N08) — `#[repr(C)]`, 112 byte (xem `shaders/tone/common.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct ToneParamsGpu {
    pub amps: [f32; 4],
    pub w_hs: [f32; 4],
    pub w_wb: [f32; 4],
    pub contrast: [f32; 4],
    pub luma: [f32; 4],
    pub grid: [f32; 4],
    pub roi: [u32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    // TC-UNIT-TONE-005: size_of ToneParams 112 + Pod/Zeroable
    #[test]
    fn uniform_sizes() {
        assert_eq!(size_of::<ToneParamsGpu>(), 112);
        assert_eq!(bytemuck::bytes_of(&ToneParamsGpu::zeroed()).len(), 112);
    }

    // TC-UNIT-TONE-005: offset Rust khớp offset naga reflect từ tone/common.wgsl
    #[test]
    fn uniform_offsets_match_naga() {
        let src = format!(
            "{}\n@group(0) @binding(0) var<uniform> TP : ToneParams;\n",
            include_str!("../../../literaw-gpu/shaders/tone/common.wgsl")
        );
        let Ok(module) = naga::front::wgsl::parse_str(&src) else {
            panic!("tone/common.wgsl không parse được");
        };
        let flags = naga::valid::ValidationFlags::all();
        if naga::valid::Validator::new(flags, naga::valid::Capabilities::empty())
            .validate(&module)
            .is_err()
        {
            panic!("tone/common.wgsl không validate");
        }
        let tp = [
            ("amps", offset_of!(ToneParamsGpu, amps)),
            ("w_hs", offset_of!(ToneParamsGpu, w_hs)),
            ("w_wb", offset_of!(ToneParamsGpu, w_wb)),
            ("contrast", offset_of!(ToneParamsGpu, contrast)),
            ("luma", offset_of!(ToneParamsGpu, luma)),
            ("grid", offset_of!(ToneParamsGpu, grid)),
            ("roi", offset_of!(ToneParamsGpu, roi)),
        ];
        check_struct(&module, "ToneParams", size_of::<ToneParamsGpu>(), &tp);
    }

    // TC-UNIT-TONE-005: is_identity đúng cho params mặc định (REQ-P05-21)
    #[test]
    fn default_tone_is_identity() {
        let r = ToneResolved::from_params(&Tone::default(), &TONE_CONSTS_V1);
        assert!(r.is_identity());
        assert_eq!(r.method, ToneMethodResolved::BilateralGrid);

        let r2 = ToneResolved::from_params(
            &Tone {
                highlights: -50,
                method: ToneMethod::Llf,
                ..Tone::default()
            },
            &TONE_CONSTS_V1,
        );
        assert!(!r2.is_identity());
        let llf = if cfg!(feature = "patent-review-filters") {
            ToneMethodResolved::Llf
        } else {
            ToneMethodResolved::BilateralGrid
        };
        assert_eq!(r2.method, llf);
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
