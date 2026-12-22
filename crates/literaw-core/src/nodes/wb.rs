//! SPEC-P05 T-P05-01 — kiểu hợp đồng White Balance (N05), DRT v1 (N18) và Vib/Sat (N11),
//! cùng layout uniform `DrtParamsGpu`/`VibSatParamsGpu` khớp `literaw-gpu/shaders/color/common.wgsl`.
use crate::params::{Wb, WbMode};
use bytemuck::{Pod, Zeroable};
use literaw_color::cct::{cct_duv_from_xy, xy_from_cct_duv};
use literaw_color::dng::CameraColorModel;
use literaw_color::primaries::{D65_XY, Xy};
use serde::{Deserialize, Serialize};

/// Hệ số chuyển đổi tint sang Duv: tint > 0 = magenta (Duv < 0) — Q-P05-05.
pub const TINT_TO_DUV: f64 = -1.0 / 3000.0;
pub const TEMP_RANGE: (u16, u16) = (2000, 50000);
pub const TINT_RANGE: (i16, i16) = (-150, 150);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WbSource {
    AsShot,
    AsShotFallbackD65,
    Auto,
    Custom,
    Picker,
}

/// Kết quả giải WB cho 1 ảnh; `mul` đi vào `ColorBaseParams.wb_mul` (P04).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WbResolved {
    pub mul: [f32; 3],
    pub temp_k: f64,
    pub tint: f64,
    pub source: WbSource,
}

impl WbResolved {
    /// Trả về `true` nếu tham số WB ở trạng thái trung tính (`as_shot`, REQ-P05-21).
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.source == WbSource::AsShot
    }
}

/// Kiểm tra nhanh `Wb` ở trạng thái trung tính (`mode == WbMode::AsShot`, REQ-P05-21).
#[must_use]
pub fn wb_is_identity(p: &Wb) -> bool {
    p.mode == WbMode::AsShot
}

/// Sàn cho thành phần neutral: (temp, tint) cực trị có thể cho neutral ≤ 0 (màu không thực).
const MIN_NEUTRAL: f64 = 0.01;

#[allow(clippy::cast_possible_truncation)] // multiplier ≤ 100
fn neutral_mul(model: &CameraColorModel, xy: Xy) -> Option<[f32; 3]> {
    let cn = model.neutral_for_xy(xy).ok()?;
    Some(cn.map(|c| (1.0 / c.max(MIN_NEUTRAL)) as f32))
}

/// Temp/tint → multipliers camera (G = 1), REQ-P05-02. Mỗi multiplier ≤ 100.
/// Model camera không cho được neutral ⇒ (1,1,1) + warn.
#[must_use]
pub fn multipliers_from_temp_tint(model: &CameraColorModel, temp_k: f64, tint: f64) -> [f32; 3] {
    neutral_mul(model, xy_from_cct_duv(temp_k, tint * TINT_TO_DUV)).unwrap_or_else(|| {
        tracing::warn!(temp_k, tint, "wb_neutral_invalid");
        [1.0; 3]
    })
}

/// Multipliers → (temp, tint, converged), REQ-P05-03. Không kẹp/làm tròn — caller lo.
#[must_use]
pub fn temp_tint_from_multipliers(model: &CameraColorModel, mul: [f32; 3]) -> (f64, f64, bool) {
    let [r, g, b] = mul.map(f64::from);
    let (xy, converged) = model
        .xy_for_neutral([g / r, 1.0, g / b])
        .unwrap_or((D65_XY, false));
    let (temp_k, duv) = cct_duv_from_xy(xy);
    (temp_k, duv / TINT_TO_DUV, converged)
}

/// `wb_mul` cho 1 ảnh (REQ-P05-01..04, -23). `auto` là kết quả Auto WB đã cache (T-P05-20);
/// chưa có ⇒ dùng as-shot.
#[must_use]
pub fn resolve(
    p: &Wb,
    as_shot: Option<[f32; 3]>,
    model: &CameraColorModel,
    auto: Option<WbResolved>,
) -> WbResolved {
    let source = match p.mode {
        WbMode::Custom => WbSource::Custom,
        WbMode::Picker => WbSource::Picker,
        WbMode::Auto => match auto {
            Some(r) => return r,
            None => return resolve_as_shot(as_shot, model),
        },
        WbMode::AsShot => return resolve_as_shot(as_shot, model),
    };
    let temp_k = f64::from(p.temp_k.clamp(TEMP_RANGE.0, TEMP_RANGE.1));
    let tint = f64::from(p.tint.clamp(TINT_RANGE.0, TINT_RANGE.1));
    WbResolved {
        mul: multipliers_from_temp_tint(model, temp_k, tint),
        temp_k,
        tint,
        source,
    }
}

fn resolve_as_shot(as_shot: Option<[f32; 3]>, model: &CameraColorModel) -> WbResolved {
    if let Some(m) = as_shot.filter(|m| m.iter().all(|c| c.is_finite() && *c > 0.0)) {
        let mul = [m[0] / m[1], 1.0, m[2] / m[1]];
        let (temp_k, tint, _) = temp_tint_from_multipliers(model, mul);
        return WbResolved {
            mul,
            temp_k,
            tint,
            source: WbSource::AsShot,
        };
    }
    tracing::warn!(?as_shot, "wb_as_shot_invalid");
    let (temp_k, duv) = cct_duv_from_xy(D65_XY);
    WbResolved {
        mul: neutral_mul(model, D65_XY).unwrap_or([1.0; 3]),
        temp_k,
        tint: duv / TINT_TO_DUV,
        source: WbSource::AsShotFallbackD65,
    }
}

/// Trộn `Amount` cho temp theo mired (REQ-P05-22); kết quả kẹp trong `TEMP_RANGE`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // đã kẹp TEMP_RANGE
pub fn lerp_temp_mired(t0: u16, t1: u16, a: f32) -> u16 {
    let mired = |t: u16| 1e6 / f64::from(t.clamp(TEMP_RANGE.0, TEMP_RANGE.1));
    let m = mired(t0) + f64::from(a) * (mired(t1) - mired(t0));
    let m = m.clamp(mired(TEMP_RANGE.1), mired(TEMP_RANGE.0));
    (1e6 / m).round() as u16
}

/// Hằng số Auto WB (plan §2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AwbConsts {
    pub p: f64,
    pub dark_frac: f32,
    pub chroma_top: f32,
    pub skin_cut: f32,
}

pub const AWB_CONSTS_V1: AwbConsts = AwbConsts {
    p: 6.0,
    dark_frac: 1.0 / 256.0,
    chroma_top: 0.05,
    skin_cut: 0.5,
};

/// Uniform DRT v1 (N18) — `#[repr(C)]`, 128 byte (xem `shaders/color/common.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct DrtParamsGpu {
    pub m_in: [[f32; 4]; 3],
    pub m_in_inv: [[f32; 4]; 3],
    pub curve: [f32; 4],
    pub misc: [f32; 4],
}

/// Uniform Vibrance/Saturation (N11) — `#[repr(C)]`, 32 byte (xem `shaders/color/common.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct VibSatParamsGpu {
    pub vs: [f32; 4],
    pub protect: [f32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    // TC-UNIT-TONE-005: size_of DrtParams 128, VibSatParams 32 + Pod/Zeroable
    #[test]
    fn uniform_sizes() {
        assert_eq!(size_of::<DrtParamsGpu>(), 128);
        assert_eq!(size_of::<VibSatParamsGpu>(), 32);
        assert_eq!(bytemuck::bytes_of(&DrtParamsGpu::zeroed()).len(), 128);
        assert_eq!(bytemuck::bytes_of(&VibSatParamsGpu::zeroed()).len(), 32);
    }

    // TC-UNIT-TONE-005: offset Rust khớp offset naga reflect từ color/common.wgsl
    #[test]
    fn uniform_offsets_match_naga() {
        let src = format!(
            "{}\n@group(0) @binding(0) var<uniform> D : DrtParams;\n@group(0) @binding(1) var<uniform> V : VibSatParams;\n",
            include_str!("../../../literaw-gpu/shaders/color/common.wgsl")
        );
        let Ok(module) = naga::front::wgsl::parse_str(&src) else {
            panic!("color/common.wgsl không parse được");
        };
        let flags = naga::valid::ValidationFlags::all();
        if naga::valid::Validator::new(flags, naga::valid::Capabilities::empty())
            .validate(&module)
            .is_err()
        {
            panic!("color/common.wgsl không validate");
        }
        let drt = [
            ("m_in", offset_of!(DrtParamsGpu, m_in)),
            ("m_in_inv", offset_of!(DrtParamsGpu, m_in_inv)),
            ("curve", offset_of!(DrtParamsGpu, curve)),
            ("misc", offset_of!(DrtParamsGpu, misc)),
        ];
        check_struct(&module, "DrtParams", size_of::<DrtParamsGpu>(), &drt);

        let vs = [
            ("vs", offset_of!(VibSatParamsGpu, vs)),
            ("protect", offset_of!(VibSatParamsGpu, protect)),
        ];
        check_struct(&module, "VibSatParams", size_of::<VibSatParamsGpu>(), &vs);
    }

    // TC-UNIT-TONE-005: is_identity đúng cho params mặc định (REQ-P05-21)
    #[test]
    fn default_wb_is_identity() {
        assert!(wb_is_identity(&Wb::default()));
        let custom = Wb {
            mode: WbMode::Custom,
            ..Wb::default()
        };
        assert!(!wb_is_identity(&custom));
        let resolved_as_shot = WbResolved {
            mul: [1.0, 1.0, 1.0],
            temp_k: 5500.0,
            tint: 0.0,
            source: WbSource::AsShot,
        };
        assert!(resolved_as_shot.is_identity());
        let resolved_custom = WbResolved {
            source: WbSource::Custom,
            ..resolved_as_shot
        };
        assert!(!resolved_custom.is_identity());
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
