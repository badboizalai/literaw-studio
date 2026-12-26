//! SPEC-M01 T-M01-08 — Naga WGSL validation and Rust/WGSL struct layout parity.
// TC-INT-MASK-007 (DoD: naga offset test struct)

#![allow(clippy::expect_used)]

use std::mem::{offset_of, size_of};

use literaw_gpu::nodes::mask::{
    AnalyticView, DabGpu, DabsView, MASK_ANALYTIC_WGSL, MASK_DABS_WGSL, MASK_FEATHER_WGSL,
    MaskFeatherParams, MaskGpuParams,
};
use naga::{
    TypeInner,
    valid::{Capabilities, ValidationFlags, Validator},
};

fn validate_wgsl(src: &str) -> naga::Module {
    let module = naga::front::wgsl::parse_str(src).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");
    module
}

fn struct_layout(module: &naga::Module, name: &str) -> (usize, Vec<(String, usize)>) {
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("struct {name} missing in WGSL"));
    match &ty.inner {
        TypeInner::Struct { members, span } => (
            *span as usize,
            members
                .iter()
                .map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize))
                .collect(),
        ),
        other => panic!("{name} is not a struct: {other:?}"),
    }
}

fn assert_fields(actual: &[(String, usize)], expected: &[(&str, usize)]) {
    let actual: Vec<(&str, usize)> = actual.iter().map(|(n, o)| (n.as_str(), *o)).collect();
    assert_eq!(actual, expected);
}

// TC-INT-MASK-007: mask_analytic.wgsl validates and MaskGpuParams/AnalyticView offsets match Rust.
#[test]
fn mask_analytic_wgsl_layout_matches_rust() {
    let module = validate_wgsl(MASK_ANALYTIC_WGSL);
    assert!(module.entry_points.iter().any(|e| e.name == "main"));

    let (span, fields) = struct_layout(&module, "MaskGpuParams");
    assert_eq!(span, size_of::<MaskGpuParams>());
    assert_eq!(span, 128);
    assert_fields(
        &fields,
        &[
            ("kind", offset_of!(MaskGpuParams, kind)),
            ("op", offset_of!(MaskGpuParams, op)),
            ("invert", offset_of!(MaskGpuParams, invert)),
            ("opacity", offset_of!(MaskGpuParams, opacity)),
            ("p", offset_of!(MaskGpuParams, p)),
            ("samples", offset_of!(MaskGpuParams, samples)),
        ],
    );

    let (span, fields) = struct_layout(&module, "AnalyticView");
    assert_eq!(span, size_of::<AnalyticView>());
    assert_eq!(span, 32);
    assert_fields(
        &fields,
        &[
            ("size", offset_of!(AnalyticView, size)),
            ("o_scale", offset_of!(AnalyticView, o_scale)),
            ("is_base", offset_of!(AnalyticView, is_base)),
            ("raster_is_u16", offset_of!(AnalyticView, raster_is_u16)),
            ("_pad", offset_of!(AnalyticView, _pad)),
        ],
    );
}

// TC-INT-MASK-007: mask_dabs.wgsl validates and DabGpu/DabsView offsets match Rust.
#[test]
fn mask_dabs_wgsl_layout_matches_rust() {
    let module = validate_wgsl(MASK_DABS_WGSL);
    assert!(module.entry_points.iter().any(|e| e.name == "main"));

    let (span, fields) = struct_layout(&module, "DabGpu");
    assert_eq!(span, size_of::<DabGpu>());
    assert_eq!(span, 48);
    assert_fields(
        &fields,
        &[
            ("c", offset_of!(DabGpu, c)),
            ("r_eff", offset_of!(DabGpu, r_eff)),
            ("flow_eff", offset_of!(DabGpu, flow_eff)),
            ("density", offset_of!(DabGpu, density)),
            ("feather", offset_of!(DabGpu, feather)),
            ("stroke_idx", offset_of!(DabGpu, stroke_idx)),
            ("flags", offset_of!(DabGpu, flags)),
            ("c_ref", offset_of!(DabGpu, c_ref)),
        ],
    );

    let (span, fields) = struct_layout(&module, "DabsView");
    assert_eq!(span, size_of::<DabsView>());
    assert_eq!(span, 64);
    assert_fields(
        &fields,
        &[
            ("size", offset_of!(DabsView, size)),
            ("o_scale", offset_of!(DabsView, o_scale)),
            ("bins_x", offset_of!(DabsView, bins_x)),
            ("row_words", offset_of!(DabsView, row_words)),
            ("level_scale", offset_of!(DabsView, level_scale)),
            ("has_guide", offset_of!(DabsView, has_guide)),
            ("base_size", offset_of!(DabsView, base_size)),
            ("guide_size", offset_of!(DabsView, guide_size)),
            ("guide_offset", offset_of!(DabsView, guide_offset)),
            ("_pad", offset_of!(DabsView, _pad)),
        ],
    );
}

// TC-INT-MASK-007: mask_feather.wgsl validates and MaskFeatherParams offsets match Rust.
#[test]
fn mask_feather_wgsl_layout_matches_rust() {
    let module = validate_wgsl(MASK_FEATHER_WGSL);
    for entry in ["refine_pass", "blur_h", "blur_v", "resample_finalize"] {
        assert!(
            module.entry_points.iter().any(|e| e.name == entry),
            "missing entry point {entry}"
        );
    }

    let (span, fields) = struct_layout(&module, "MaskFeatherParams");
    assert_eq!(span, size_of::<MaskFeatherParams>());
    assert_eq!(span, 64);
    assert_fields(
        &fields,
        &[
            ("src_size", offset_of!(MaskFeatherParams, src_size)),
            ("roi_origin", offset_of!(MaskFeatherParams, roi_origin)),
            ("roi_size", offset_of!(MaskFeatherParams, roi_size)),
            ("contrast", offset_of!(MaskFeatherParams, contrast)),
            ("spatial_exp", offset_of!(MaskFeatherParams, spatial_exp)),
            (
                "smooth_radius",
                offset_of!(MaskFeatherParams, smooth_radius),
            ),
            ("blur_radius", offset_of!(MaskFeatherParams, blur_radius)),
            ("from_level", offset_of!(MaskFeatherParams, from_level)),
            ("to_level", offset_of!(MaskFeatherParams, to_level)),
            ("invert", offset_of!(MaskFeatherParams, invert)),
            ("opacity", offset_of!(MaskFeatherParams, opacity)),
            ("_pad", offset_of!(MaskFeatherParams, _pad)),
        ],
    );
}
