//! SPEC-P08 T-P08-01: `LookParamsGpu` (Rust, 64 B) phải khớp `struct LookParams` trong look.wgsl.

// TC-UNIT-PRF-007
use literaw_color::lut::LookParamsGpu;
use std::mem::{offset_of, size_of};

const LOOK_WGSL: &str = include_str!("../shaders/color/look.wgsl");

#[test]
// TC-UNIT-PRF-007
fn look_params_gpu_is_64_bytes() {
    assert_eq!(size_of::<LookParamsGpu>(), 64);
}

#[test]
// TC-UNIT-PRF-007
fn look_params_rust_offsets_match_contract() {
    assert_eq!(offset_of!(LookParamsGpu, domain_min), 0);
    assert_eq!(offset_of!(LookParamsGpu, domain_max), 16);
    assert_eq!(offset_of!(LookParamsGpu, amount), 32);
    assert_eq!(offset_of!(LookParamsGpu, skin_k), 36);
    assert_eq!(offset_of!(LookParamsGpu, size3d), 40);
    assert_eq!(offset_of!(LookParamsGpu, size1d), 44);
    assert_eq!(offset_of!(LookParamsGpu, input_space), 48);
    assert_eq!(offset_of!(LookParamsGpu, has_mask), 52);
    assert_eq!(offset_of!(LookParamsGpu, enabled), 56);
    assert_eq!(offset_of!(LookParamsGpu, skin_scope), 60);
}

#[test]
// TC-UNIT-PRF-007
fn look_wgsl_struct_layout_matches_rust_via_naga() {
    let module = naga::front::wgsl::parse_str(LOOK_WGSL).expect("look.wgsl parses");
    let (_, var) = module
        .global_variables
        .iter()
        .find(|(_, v)| v.name.as_deref() == Some("look"))
        .expect("global `look` exists");
    let ty = &module.types[var.ty];
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("`look` is not a struct");
    };
    assert_eq!(*span, 64, "WGSL span of LookParams");
    let expected = [
        ("domain_min", 0),
        ("domain_max", 16),
        ("amount", 32),
        ("skin_k", 36),
        ("size3d", 40),
        ("size1d", 44),
        ("input_space", 48),
        ("has_mask", 52),
        ("enabled", 56),
        ("skin_scope", 60),
    ];
    assert_eq!(members.len(), expected.len());
    for (m, (name, off)) in members.iter().zip(expected) {
        assert_eq!(m.name.as_deref(), Some(name));
        assert_eq!(m.offset, off, "offset of {name}");
    }
}
