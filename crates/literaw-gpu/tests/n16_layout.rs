//! TC-INT-FX-002 — Rust layout of the N16 kernel's uniforms and WGSL validation.
#![allow(clippy::unwrap_used)]

use std::mem::{offset_of, size_of};

use literaw_gpu::nodes::effects::{
    EFFECTS_WGSL, EffectsUniform, GrainUniform, HALATION_WGSL, PYRAMID_WGSL,
};

// TC-INT-FX-002
#[test]
fn n16_uniforms_match_wgsl() {
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    );
    for (name, src) in [
        ("pyramid.wgsl", PYRAMID_WGSL),
        ("halation.wgsl", HALATION_WGSL),
    ] {
        let m = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{name}: {e}"));
        validator
            .validate(&m)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }

    let module = naga::front::wgsl::parse_str(EFFECTS_WGSL).unwrap();
    validator.validate(&module).unwrap();

    let check = |name, size, fields: &[(&str, usize)]| {
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some(name))
            .unwrap();
        let naga::TypeInner::Struct { members, span } = &ty.inner else {
            panic!("{name} is not a WGSL struct");
        };
        assert_eq!(*span as usize, size);
        assert_eq!(members.len(), fields.len());
        for (member, &(field, offset)) in members.iter().zip(fields) {
            assert_eq!(member.name.as_deref(), Some(field));
            assert_eq!(member.offset as usize, offset, "{name}.{field}");
        }
    };
    assert_eq!(size_of::<EffectsUniform>(), 144);
    check(
        "EffectsUniform",
        size_of::<EffectsUniform>(),
        &[
            ("grain", offset_of!(EffectsUniform, grain)),
            ("view_size_px", offset_of!(EffectsUniform, view_size_px)),
            ("vignette_s", offset_of!(EffectsUniform, vignette_s)),
            ("vignette_shape", offset_of!(EffectsUniform, vignette_shape)),
            ("vignette_h", offset_of!(EffectsUniform, vignette_h)),
            ("enable_mask", offset_of!(EffectsUniform, enable_mask)),
            ("grid_scale", offset_of!(EffectsUniform, grid_scale)),
            ("uv_origin", offset_of!(EffectsUniform, uv_origin)),
            ("uv_scale", offset_of!(EffectsUniform, uv_scale)),
            ("halation_tint", offset_of!(EffectsUniform, halation_tint)),
            ("glow_gain", offset_of!(EffectsUniform, glow_gain)),
            ("glow_mode", offset_of!(EffectsUniform, glow_mode)),
            ("padding", offset_of!(EffectsUniform, padding)),
        ],
    );
    check(
        "GrainParams",
        size_of::<GrainUniform>(),
        &[
            ("seed", offset_of!(GrainUniform, seed)),
            ("sample_count", offset_of!(GrainUniform, sample_count)),
            ("frequency", offset_of!(GrainUniform, frequency)),
            ("amplitude", offset_of!(GrainUniform, amplitude)),
            ("octave_weights", offset_of!(GrainUniform, octave_weights)),
            ("sample_step", offset_of!(GrainUniform, sample_step)),
            ("sample_weights", offset_of!(GrainUniform, sample_weights)),
        ],
    );
}
