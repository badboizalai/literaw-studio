//! SPEC-P09 uniform layout: struct WGSL khớp kích thước/offset Rust (112 B / 32 B).
// TC-UNIT-DET-005

use naga::{
    TypeInner,
    valid::{Capabilities, ValidationFlags, Validator},
};

const WGSL: &str = include_str!("../shaders/detail/uniforms.wgsl");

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
fn wgsl_uniform_structs_match_contract_layout() {
    let module = naga::front::wgsl::parse_str(WGSL).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");

    let (span, members) = struct_layout(&module, "DenoiseParams");
    assert_eq!(span, 112);
    assert_members(
        &members,
        &[
            ("a", 0),
            ("b", 16),
            ("wb", 32),
            ("g_luma", 48),
            ("h_chroma", 64),
            ("k_y", 80),
            ("k_c", 84),
            ("retain", 88),
            ("level_noise", 92),
            ("scale", 96),
            ("dilation", 100),
            ("_pad0", 104),
            ("_pad1", 108),
        ],
    );

    let (span, members) = struct_layout(&module, "SharpenParams");
    assert_eq!(span, 32);
    assert_members(
        &members,
        &[
            ("sigma", 0),
            ("k", 4),
            ("tau", 8),
            ("mask_t", 12),
            ("mask_mu", 16),
            ("radius_px", 20),
            ("enabled", 24),
            ("_pad", 28),
        ],
    );
}
