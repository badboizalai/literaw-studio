//! SPEC-P07 T-P07-01 — layout uniform HSL/grading khớp naga reflect (TC-UNIT-HSL-006).

fn reflect(src: &str) -> naga::Module {
    let Ok(module) = naga::front::wgsl::parse_str(src) else {
        panic!("WGSL không parse được");
    };
    let flags = naga::valid::ValidationFlags::all();
    if naga::valid::Validator::new(flags, naga::valid::Capabilities::empty())
        .validate(&module)
        .is_err()
    {
        panic!("WGSL không validate");
    }
    module
}

fn struct_layout(module: &naga::Module, name: &str) -> (u32, Vec<(String, u32)>) {
    let found = module
        .types
        .iter()
        .find_map(|(_, t)| match (&t.name, &t.inner) {
            (Some(n), naga::TypeInner::Struct { members, span }) if n == name => {
                Some((members, *span))
            }
            _ => None,
        });
    let (members, span) = found.unwrap_or_else(|| panic!("không thấy struct {name}"));
    let fields = members
        .iter()
        .map(|m| (m.name.clone().unwrap_or_default(), m.offset))
        .collect();
    (span, fields)
}

fn assert_fields(fields: &[(String, u32)], expect: &[(&str, u32)]) {
    assert_eq!(fields.len(), expect.len(), "số field");
    for ((n, o), (en, eo)) in fields.iter().zip(expect) {
        assert_eq!((n.as_str(), *o), (*en, *eo));
    }
}

// TC-UNIT-HSL-006: HslParams 224 B, offset khớp HslParamsGpu
#[test]
fn hsl_params_layout_matches_naga() {
    let module = reflect(include_str!("../shaders/color/hsl.wgsl"));
    let (span, fields) = struct_layout(&module, "HslParams");
    assert_eq!(span, 224);
    assert_fields(
        &fields,
        &[
            ("centers", 0),
            ("gap_pos", 32),
            ("gap_neg", 64),
            ("hue", 96),
            ("sat", 128),
            ("lum", 160),
            ("consts", 192),
            ("vibsat", 208),
        ],
    );
}

// TC-UNIT-HSL-006: GradingParams 96 B, offset khớp GradingParamsGpu
#[test]
fn grading_params_layout_matches_naga() {
    let module = reflect(include_str!("../shaders/color/grading.wgsl"));
    let (span, fields) = struct_layout(&module, "GradingParams");
    assert_eq!(span, 96);
    assert_fields(
        &fields,
        &[
            ("tint_sm", 0),
            ("tint_hg", 16),
            ("lum", 32),
            ("masks", 48),
            ("lp", 64),
            ("pad", 80),
        ],
    );
}
