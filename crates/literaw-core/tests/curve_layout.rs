// SPEC-P06 T-P06-01 — layout uniform CurveParamsGpu khớp curve.wgsl (naga) + is_identity mặc định.
use std::mem::{offset_of, size_of};

use literaw_core::nodes::curve::{CurveParamsGpu, is_identity};
use literaw_core::params::Curve;

const CURVE_WGSL: &str = concat!(
    include_str!("../../literaw-gpu/shaders/color/common.wgsl"),
    include_str!("../../literaw-gpu/shaders/color/transfer.wgsl"),
    include_str!("../../literaw-gpu/shaders/color/curve.wgsl"),
);

// TC-UNIT-CRV-007: size_of CurveParamsGpu = 32 và offset khớp naga reflect từ curve.wgsl
#[test]
fn curve_params_layout_matches_naga() {
    assert_eq!(size_of::<CurveParamsGpu>(), 32);

    let module = naga::front::wgsl::parse_str(CURVE_WGSL).expect("curve.wgsl không parse được");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("curve.wgsl không validate");

    let found = module
        .types
        .iter()
        .find_map(|(_, t)| match (&t.name, &t.inner) {
            (Some(n), naga::TypeInner::Struct { members, span }) if n == "CurveParams" => {
                Some((members, *span))
            }
            _ => None,
        });
    let (members, span) = found.expect("không thấy struct CurveParams");
    assert_eq!(
        span as usize,
        size_of::<CurveParamsGpu>(),
        "CurveParams span"
    );

    let expect = [
        ("flags", offset_of!(CurveParamsGpu, flags)),
        ("consts", offset_of!(CurveParamsGpu, consts)),
    ];
    assert_eq!(members.len(), expect.len(), "CurveParams số field");
    for (m, (en, eo)) in members.iter().zip(expect) {
        assert_eq!(m.name.as_deref(), Some(en), "CurveParams tên field");
        assert_eq!(m.offset as usize, eo, "CurveParams.{en} offset");
    }
}

// TC-UNIT-CRV-007: tham số mặc định là đồng nhất (REQ-P06-10)
#[test]
fn default_curve_is_identity() {
    assert!(is_identity(&Curve::default()));
}
