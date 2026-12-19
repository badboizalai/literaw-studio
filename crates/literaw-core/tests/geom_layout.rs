//! SPEC-P10 uniform layout: struct WGSL khớp kích thước/offset Rust (48 B / 192 B).
// TC-UNIT-GEO-006

use literaw_core::geom::{VignetteParamsGpu, WarpParamsGpu};
use naga::{
    TypeInner,
    valid::{Capabilities, ValidationFlags, Validator},
};

const WGSL: &str = include_str!("../../literaw-gpu/shaders/geom/uniforms.wgsl");

/// (span, [(member name, offset)]) của struct `name`.
fn struct_layout(module: &naga::Module, name: &str) -> (u32, Vec<(String, u32)>) {
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("struct {name} không tồn tại"));
    match &ty.inner {
        TypeInner::Struct { members, span } => (
            *span,
            members
                .iter()
                .map(|m| (m.name.clone().unwrap_or_default(), m.offset))
                .collect(),
        ),
        other => panic!("{name} không phải struct: {other:?}"),
    }
}

fn assert_members(actual: &[(String, u32)], expected: &[(&str, u32)]) {
    let actual: Vec<(&str, u32)> = actual.iter().map(|(n, o)| (n.as_str(), *o)).collect();
    assert_eq!(actual, expected);
}

#[test]
fn rust_gpu_structs_have_contract_sizes() {
    assert_eq!(std::mem::size_of::<VignetteParamsGpu>(), 48);
    assert_eq!(std::mem::size_of::<WarpParamsGpu>(), 192);
}

#[test]
fn wgsl_geom_structs_match_contract_layout() {
    let module = naga::front::wgsl::parse_str(WGSL).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");

    let (span, members) = struct_layout(&module, "VignetteParams");
    assert_eq!(span, 48);
    assert_members(
        &members,
        &[
            ("center", 0),
            ("r_norm", 8),
            ("v", 12),
            ("k", 16),
            ("enabled", 32),
            ("_pad0", 36),
            ("_pad1", 40),
            ("_pad2", 44),
        ],
    );

    let (span, members) = struct_layout(&module, "WarpParams");
    assert_eq!(span, 192);
    assert_members(
        &members,
        &[
            ("crop_center", 0),
            ("crop_half", 8),
            ("out_size", 16),
            ("cos_t", 24),
            ("sin_t", 28),
            ("h_inv", 32),
            ("orient_inv", 80),
            ("o_center", 96),
            ("c_center", 104),
            ("dist_coef", 112),
            ("tca_r", 128),
            ("tca_b", 144),
            ("r_norm", 160),
            ("dist_s", 164),
            ("s_auto", 168),
            ("dist_model", 172),
            ("tca_model", 176),
            ("filter_mode", 180),
            ("support", 184),
            ("src_w_h", 188),
        ],
    );
}
