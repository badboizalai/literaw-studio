//! SPEC-P03 T-P03-01 — kiểu hợp đồng N04 demosaic: `DemosaicAlgo`, `resolve_algo`, `key_ext`,
//! và layout uniform `DemosaicParams`/`AlgoParams` khớp `literaw-gpu/shaders/demosaic/common.wgsl`.
use crate::params::{DemosaicMethod, HlReconstruct};
use bytemuck::{Pod, Zeroable};

pub mod falsecolor;
pub mod halfsize;
pub mod markesteijn;
pub mod normalize;
pub mod pad;
pub mod rcd;
pub mod tile;

/// shortcut: bản tạm của `literaw_core::graph::Quality` (SPEC-P02 graph_types.rs chưa có trong repo);
/// thay bằng type đó khi graph module được merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Interactive,
    Settled,
    Export,
}

/// Thuật toán sau khi giải quyết `auto` (REQ-P03-08). Giá trị u8 ổn định — nằm trong cache key ext.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DemosaicAlgo {
    HalfSize = 1,
    Rcd = 2,
    Hq = 3,
    Markesteijn1 = 4,
    Markesteijn3 = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfaKind {
    Bayer,
    XTrans,
}

/// REQ-P03-08/09. `first_frame` = render đầu tiên sau khi mở ảnh.
/// Trả về (algo, warn_mismatch).
#[must_use]
pub fn resolve_algo(
    method: DemosaicMethod,
    cfa: CfaKind,
    q: Quality,
    level: u8,
    first_frame: bool,
) -> (DemosaicAlgo, bool) {
    let bayer = cfa == CfaKind::Bayer;
    let (algo, warn) = match method {
        DemosaicMethod::Auto => {
            let fast = q == Quality::Interactive || (q == Quality::Settled && level >= 1);
            let algo = match (fast, bayer) {
                (true, true) => DemosaicAlgo::Rcd,
                (true, false) => DemosaicAlgo::Markesteijn1,
                (false, true) => DemosaicAlgo::Hq,
                (false, false) => DemosaicAlgo::Markesteijn3,
            };
            (algo, false)
        }
        DemosaicMethod::Rcd if bayer => (DemosaicAlgo::Rcd, false),
        DemosaicMethod::Rcd => (DemosaicAlgo::Markesteijn1, true),
        DemosaicMethod::Hq if bayer => (DemosaicAlgo::Hq, false),
        DemosaicMethod::Hq => (DemosaicAlgo::Markesteijn3, true),
        DemosaicMethod::Markesteijn1 if bayer => (DemosaicAlgo::Rcd, true),
        DemosaicMethod::Markesteijn1 => (DemosaicAlgo::Markesteijn1, false),
        DemosaicMethod::Markesteijn3 if bayer => (DemosaicAlgo::Hq, true),
        DemosaicMethod::Markesteijn3 => (DemosaicAlgo::Markesteijn3, false),
    };
    if first_frame {
        (DemosaicAlgo::HalfSize, warn)
    } else {
        (algo, warn)
    }
}

/// Key ext (plan §6) — nối vào cache_key của P02. `hl_impl_version` bị ép 0 khi `hl == Off` (REQ-P02-35).
#[must_use]
pub fn key_ext(
    algo: DemosaicAlgo,
    tile: u32,
    halo: u32,
    hl: HlReconstruct,
    hl_impl_version: u32,
) -> [u8; 12] {
    let t = u16::try_from(tile).unwrap_or(u16::MAX).to_le_bytes();
    let ver = if hl == HlReconstruct::Off {
        0
    } else {
        hl_impl_version
    };
    let v = ver.to_le_bytes();
    [
        algo as u8,
        t[0],
        t[1],
        u8::try_from(halo).unwrap_or(u8::MAX),
        hl as u8,
        v[0],
        v[1],
        v[2],
        v[3],
        0,
        0,
        0,
    ]
}

/// Uniform N04/N01 — `#[repr(C)]`, 496 byte (xem common.wgsl).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct DemosaicParams {
    pub tile_origin: [i32; 2],
    pub tile_size: [u32; 2],
    pub image_size: [u32; 2],
    pub core_origin: [u32; 2],
    pub core_size: [u32; 2],
    pub cfa_period: u32,
    pub algo: u32,
    pub black: [[f32; 4]; 9],
    pub inv_range: [[f32; 4]; 9],
    pub cfa: [[u32; 4]; 9],
    pub wb_ref: [f32; 4],
}

/// Hằng số thuật toán — 32 byte (xem common.wgsl).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct AlgoParams {
    pub eps: f32,
    pub clip_frac: f32,
    pub green_clamp: f32,
    pub decide_tau: f32,
    pub homog_k: f32,
    pub select_frac: f32,
    pub n_dirs: u32,
    pub pass_index: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::DemosaicMethod as M;
    use std::mem::{offset_of, size_of};

    // TC-UNIT-DEMOS-004: bảng resolve_algo (REQ-P03-08/09)
    #[test]
    fn resolve_table() {
        use CfaKind::{Bayer as B, XTrans as X};
        use DemosaicAlgo as A;
        use Quality::{Export, Interactive, Settled};
        type Case = (M, CfaKind, Quality, u8, bool, (A, bool));
        let cases: &[Case] = &[
            (M::Auto, B, Interactive, 0, true, (A::HalfSize, false)),
            (M::Auto, X, Export, 0, true, (A::HalfSize, false)),
            (M::Auto, B, Interactive, 0, false, (A::Rcd, false)),
            (M::Auto, X, Interactive, 0, false, (A::Markesteijn1, false)),
            (M::Auto, B, Settled, 1, false, (A::Rcd, false)),
            (M::Auto, X, Settled, 2, false, (A::Markesteijn1, false)),
            (M::Auto, B, Settled, 0, false, (A::Hq, false)),
            (M::Auto, X, Settled, 0, false, (A::Markesteijn3, false)),
            (M::Auto, B, Export, 3, false, (A::Hq, false)),
            (M::Auto, X, Export, 0, false, (A::Markesteijn3, false)),
            (M::Rcd, B, Settled, 0, false, (A::Rcd, false)),
            (M::Hq, B, Export, 0, false, (A::Hq, false)),
            (
                M::Markesteijn1,
                X,
                Settled,
                0,
                false,
                (A::Markesteijn1, false),
            ),
            (
                M::Markesteijn3,
                X,
                Export,
                0,
                false,
                (A::Markesteijn3, false),
            ),
            (M::Rcd, X, Settled, 0, false, (A::Markesteijn1, true)),
            (M::Hq, X, Export, 0, false, (A::Markesteijn3, true)),
            (M::Markesteijn1, B, Settled, 0, false, (A::Rcd, true)),
            (M::Markesteijn3, B, Export, 0, false, (A::Hq, true)),
        ];
        for &(m, cfa, q, lvl, ff, want) in cases {
            assert_eq!(
                resolve_algo(m, cfa, q, lvl, ff),
                want,
                "{m:?} {cfa:?} {q:?} L{lvl} ff={ff}"
            );
        }
    }

    // TC-UNIT-DEMOS-004: key_ext (cache key, REQ-P02-35)
    #[test]
    fn key_ext_layout() {
        assert_eq!(
            key_ext(DemosaicAlgo::Hq, 1024, 16, HlReconstruct::Clip, 7),
            [3, 0x00, 0x04, 16, 1, 7, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            key_ext(DemosaicAlgo::Rcd, 512, 8, HlReconstruct::Off, 9)[5..9],
            [0, 0, 0, 0]
        );
    }

    // TC-UNIT-DEMOS-007: size_of khớp 496 / 32 + Pod/Zeroable
    #[test]
    fn uniform_sizes() {
        assert_eq!(size_of::<DemosaicParams>(), 496);
        assert_eq!(size_of::<AlgoParams>(), 32);
        assert_eq!(bytemuck::bytes_of(&DemosaicParams::zeroed()).len(), 496);
        assert_eq!(bytemuck::bytes_of(&AlgoParams::zeroed()).len(), 32);
    }

    // TC-UNIT-DEMOS-007: offset Rust khớp offset naga reflect từ common.wgsl
    #[test]
    fn uniform_offsets_match_naga() {
        let src = format!(
            "{}\n@group(0) @binding(0) var<uniform> U : DemosaicParams;\n@group(0) @binding(1) var<uniform> A : AlgoParams;\n",
            include_str!("../../../../literaw-gpu/shaders/demosaic/common.wgsl")
        );
        let Ok(module) = naga::front::wgsl::parse_str(&src) else {
            panic!("common.wgsl không parse được");
        };
        let flags = naga::valid::ValidationFlags::all();
        if naga::valid::Validator::new(flags, naga::valid::Capabilities::empty())
            .validate(&module)
            .is_err()
        {
            panic!("common.wgsl không validate");
        }
        let p = [
            ("tile_origin", offset_of!(DemosaicParams, tile_origin)),
            ("tile_size", offset_of!(DemosaicParams, tile_size)),
            ("image_size", offset_of!(DemosaicParams, image_size)),
            ("core_origin", offset_of!(DemosaicParams, core_origin)),
            ("core_size", offset_of!(DemosaicParams, core_size)),
            ("cfa_period", offset_of!(DemosaicParams, cfa_period)),
            ("algo", offset_of!(DemosaicParams, algo)),
            ("black", offset_of!(DemosaicParams, black)),
            ("inv_range", offset_of!(DemosaicParams, inv_range)),
            ("cfa", offset_of!(DemosaicParams, cfa)),
            ("wb_ref", offset_of!(DemosaicParams, wb_ref)),
        ];
        check_struct(&module, "DemosaicParams", size_of::<DemosaicParams>(), &p);
        let a = [
            ("eps", offset_of!(AlgoParams, eps)),
            ("clip_frac", offset_of!(AlgoParams, clip_frac)),
            ("green_clamp", offset_of!(AlgoParams, green_clamp)),
            ("decide_tau", offset_of!(AlgoParams, decide_tau)),
            ("homog_k", offset_of!(AlgoParams, homog_k)),
            ("select_frac", offset_of!(AlgoParams, select_frac)),
            ("n_dirs", offset_of!(AlgoParams, n_dirs)),
            ("pass_index", offset_of!(AlgoParams, pass_index)),
        ];
        check_struct(&module, "AlgoParams", size_of::<AlgoParams>(), &a);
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
