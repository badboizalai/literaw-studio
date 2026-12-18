//! SPEC-P04 T-P04-08 spike verification tests:
//! - Encode ICC v4 (and verify v2 promotion behavior) for sRGB / Display P3 / AdobeRGB-compat / Rec.2020
//! - Read ICC v2 (from lcms2) and v4 mAB/mBA LUT display profile
//! - 17^3 f32 grid comparison: moxcms vs lcms2 within REQ-P04-13 / AC-P04-06 (max dE00 <= 0.5, mean <= 0.1)

use moxcms::ColorProfile;
use moxcms_eval::profiles::{
    LITERAW_COPYRIGHT, StandardSpace, build_lcms2_v2_srgb_bytes, build_moxcms_standard,
    build_synthetic_lut_monitor_icc, header_icc_version, tag_type_signature,
    verify_encoded_colorants,
};
use moxcms_eval::run_full_suite;

// T-P04-08 / Q-P04-05 (a): Encode ICC v4 for all 4 export spaces & verify with lcms2 + moxcms.
#[test]
fn encode_standard_icc_v4_and_verify_with_lcms2() {
    for space in [
        StandardSpace::Srgb,
        StandardSpace::DisplayP3,
        StandardSpace::AdobeRgbCompat,
        StandardSpace::Rec2020Gamma24,
    ] {
        let bytes = build_moxcms_standard(space)
            .expect("build profile")
            .encode()
            .expect("encode ICC");

        assert_eq!(header_icc_version(&bytes), Some((4, 4)));

        // Verify colorants <= 1e-4 against literaw-color f64 Bradford D50 matrix (REQ-P04-21 / AC-P04-15).
        let max_err = verify_encoded_colorants(&bytes, space, 1e-4)
            .expect("colorants should match within 1e-4");
        assert!(max_err <= 1e-4, "{space:?} colorant err {max_err}");

        // Verify lcms2 parses it cleanly as a valid matrix-shaper profile with neutral description.
        let lcms_prof = lcms2::Profile::new_icc(&bytes).expect("lcms2 parse encoded ICC");
        assert!(
            lcms_prof.is_matrix_shaper(),
            "{space:?} should be a valid matrix-shaper"
        );
        let desc = lcms_prof
            .info(lcms2::InfoType::Description, lcms2::Locale::none())
            .expect("description tag");
        assert_eq!(desc, space.description());
        let copy = lcms_prof
            .info(lcms2::InfoType::Copyright, lcms2::Locale::none())
            .expect("copyright tag");
        assert_eq!(copy, LITERAW_COPYRIGHT);
    }
}

// T-P04-08 / Q-P04-05 (a): Document moxcms 0.9.3 ICC v2 encode limitation (promotes < V4_0 to V4_0).
#[test]
fn moxcms_promotes_v2_profile_to_v4_on_encode() {
    let v2_bytes = build_lcms2_v2_srgb_bytes().expect("lcms2 v2 profile");
    assert_eq!(header_icc_version(&v2_bytes), Some((2, 4)));

    let parsed = ColorProfile::new_from_slice(&v2_bytes).expect("moxcms parse v2 ICC");
    assert!(parsed.red_trc.is_some());

    let reencoded = parsed.encode().expect("moxcms re-encode v2 profile");
    assert_eq!(
        header_icc_version(&reencoded),
        Some((4, 0)),
        "moxcms 0.9.3 promotes < V4_0 to V4_0 on encode (cannot emit ICC v2)"
    );
}

// T-P04-08 / Q-P04-05 (b): Verify moxcms & lcms2 both parse and evaluate mAB/mBA LUT display profile.
#[test]
fn lut_mab_mba_profile_parsed_by_both_engines() {
    let lut_bytes = build_synthetic_lut_monitor_icc().expect("build LUT monitor ICC");
    assert_eq!(tag_type_signature(&lut_bytes, b"A2B1"), Some(*b"mAB "));
    assert_eq!(tag_type_signature(&lut_bytes, b"B2A1"), Some(*b"mBA "));

    let mox_prof = ColorProfile::new_from_slice(&lut_bytes).expect("moxcms parse LUT ICC");
    assert!(mox_prof.lut_a_to_b_colorimetric.is_some());
    assert!(mox_prof.lut_b_to_a_colorimetric.is_some());

    let lcms_prof = lcms2::Profile::new_icc(&lut_bytes).expect("lcms2 parse LUT ICC");
    assert!(lcms_prof.is_clut(lcms2::Intent::RelativeColorimetric, 0));
    assert!(lcms_prof.is_clut(lcms2::Intent::RelativeColorimetric, 1));
}

// T-P04-08 / Q-P04-05 (c): 17^3 grid f32 transforms across sRGB/P3/AdobeRGB/Rec.2020 + LUT profile.
#[test]
fn grid_17_cubed_accuracy_vs_lcms2() {
    let results = run_full_suite().expect("run 17^3 comparison suite");
    assert_eq!(results.len(), 10);

    for r in &results {
        assert_eq!(r.stats.count, 17 * 17 * 17);
        assert!(
            r.stats.mean <= 0.1,
            "{}: mean dE00 {:.5} > 0.1",
            r.name,
            r.stats.mean
        );
        assert!(
            r.stats.max <= 0.5,
            "{}: max dE00 {:.5} > 0.5",
            r.name,
            r.stats.max
        );
    }
}
