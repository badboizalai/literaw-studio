#![allow(clippy::expect_used)]

use literaw_core::params::{DevelopParams, SourceKind, params_hash_all};
use literaw_preset::PresetFile;
use std::fs;
use std::path::Path;

fn read_valid_preset(name: &str) -> PresetFile {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/valid")
        .join(name);
    let bytes = fs::read(path).expect("read fixture");
    serde_json::from_slice(&bytes).expect("parse fixture")
}

// TC-UNIT-PRESET-003 (AC-L01-03, REQ-L01-04/05/06): Amount t = 0 returns exact A (same canonical
// bytes & params_hash, no History entry), t = 1 returns exact B, t = 0.5 lies between A and B for
// lerp paths, t = 2 clamps to schema [min, max].
#[test]
#[ignore = "T-L01-04: Amount engine resolve() not yet implemented"]
fn tc_unit_preset_003_amount_endpoints_midpoint_and_clamp() {
    let a = DevelopParams::defaults_for(SourceKind::Raw);
    let _hash_a = params_hash_all(&a);
    let _preset = read_valid_preset("v04_tone_full.literaw-preset.json");
    unimplemented!(
        "T-L01-04: resolve(plan, 0.0) == A (exact canonical bytes/hash), resolve(plan, 1.0) == B, \
         resolve(plan, 0.5) between A and B for lerp, resolve(plan, 2.0) clamped to schema bounds"
    );
}

// TC-UNIT-PRESET-004 (AC-L01-03, REQ-L01-05): interpolation per AmountRule:
// - lerp_mired: 3000 K -> 6000 K at t = 0.5 => 4000 K
// - lerp_polar: wheel (30 deg, 10) -> (190 deg, 8) at t = 0.5 via lerp_wheel (P07)
// - lerp_points: curve.rgb via lerp_points (P06)
// - scale: look.lut_id A != B, B.look.amount = 80 => round(80 * t) for t > 0; t = 0 keeps A
// - discrete: t = 0 => A, t > 0 => B
#[test]
#[ignore = "T-L01-04: Amount engine interpolation rules not yet implemented"]
fn tc_unit_preset_004_amount_rules_mired_polar_points_scale_discrete() {
    let _wb = read_valid_preset("v14_wb_absolute_custom.literaw-preset.json");
    let _wheel_curve = read_valid_preset("v40_unicode_vi_wheel_curve.literaw-preset.json");
    let _lut = read_valid_preset("v06_look_lut_cube.literaw-preset.json");
    unimplemented!(
        "T-L01-04: verify lerp_mired (3000->6000 @0.5 = 4000), lerp_polar via lerp_wheel, \
         lerp_points via P06, scale for look.amount, and discrete for enum/bool/id"
    );
}

// TC-UNIT-PRESET-022 (AC-L01-03, REQ-L01-05/06): 10,000 randomized valid (A, preset) pairs across
// t in {0.0, 0.5, 1.0, 2.0} satisfy endpoint identity, lerp monotonicity, and schema bounds.
#[test]
#[ignore = "T-L01-04: Amount engine proptest (10_000 cases) not yet implemented"]
fn tc_unit_preset_022_proptest_10000_cases() {
    let _preset = read_valid_preset("v24_all_groups_combined.literaw-preset.json");
    unimplemented!(
        "T-L01-04: run 10,000 proptest cases over valid A and preset overlays for t in [0, 0.5, 1, 2]"
    );
}

// TC-UNIT-PRESET-023 (AC-L01-05, REQ-L01-09): partial group selection & opt-in defaults:
// - default groups leave opt-in groups (wb, retouch, optics, crop_aspect) bit-identical to A
// - deselecting color leaves all color paths bit-identical to A
// - selecting wb applies WB; selecting crop_aspect (4:5 on 3:2) calls geom::fit_crop
// - selecting only color with skin_protect=60 only touches look.skin_protect & look.skin_protect_scope
#[test]
#[ignore = "T-L01-05: partial group filtering and crop_aspect fit_crop not yet implemented"]
fn tc_unit_preset_023_partial_groups_and_crop_aspect_fit() {
    let _all = read_valid_preset("v24_all_groups_combined.literaw-preset.json");
    let _crop = read_valid_preset("v22_crop_aspect_4x5.literaw-preset.json");
    let _free = read_valid_preset("v33_crop_aspect_free_ignored.literaw-preset.json");
    unimplemented!(
        "T-L01-05: verify opt-in defaults, group filtering, fit_crop for 4:5 on 3:2, \
         free/custom aspect ignored with report, and color+skin_protect cross-group rule"
    );
}

// TC-UNIT-PRESET-024 (AC-L01-06, REQ-L01-10/11): root `skin_protect` mapping:
// - P=60 + color => look.skin_protect=60, presence.skin_protect=true, look.skin_protect_scope=color_stack
// - P=60 + look only => look.skin_protect=60, scope unchanged
// - P=None => untouched
// - duplicate look.skin_protect / presence.skin_protect / look.skin_protect_scope in params => ignored + report
#[test]
#[ignore = "T-L01-07: skin_protect root mapping not yet implemented"]
fn tc_unit_preset_024_skin_protect_mapping_and_duplicate_ignore() {
    let _lut = read_valid_preset("v06_look_lut_cube.literaw-preset.json");
    let _dup = read_valid_preset("v32_duplicate_skin_protect_in_params.literaw-preset.json");
    unimplemented!(
        "T-L01-07: map root skin_protect to look.skin_protect + presence.skin_protect + \
         look.skin_protect_scope=color_stack when color is applied; ignore duplicate params paths"
    );
}

// TC-UNIT-PRESET-025 (AC-L01-07, REQ-L01-12): no extrapolation for retouch_recipe and skin_protect
// when t > 1 (Amount 200 => retouch scaled by min(t, 1) = 1.0, look.skin_protect stays 60);
// pack validation rejects amount_default > 100 (e.g. 120).
#[test]
#[ignore = "T-L01-04: no-extrapolation cap at t > 1 and pack amount_default check not yet implemented"]
fn tc_unit_preset_025_no_extrapolation_above_100_and_pack_default_limit() {
    let _retouch = read_valid_preset("v18_retouch_recipe_level2.literaw-preset.json");
    unimplemented!(
        "T-L01-04: resolve v18 at t=2.0 and assert retouch intensity == t=1.0 and \
         look.skin_protect == 60; assert pack rejects amount_default=120"
    );
}

// TC-UNIT-PRESET-026 (AC-L01-08, REQ-L01-13): relative WB from as-shot (5000 K, tint +5):
// - delta (-24 mired, +5 tint) @ t=1 => 1e6/(200-24) ~ 5682 K -> step 50 => 5700 K, tint 10
// - @ t=0.5 interpolates in mired from effective T_A=5000 K (even if stored wb.temp_k=5500)
// - re-applying same preset does not accumulate
// - absolute temp_k=60000 clamps to 50000 with report
#[test]
#[ignore = "T-L01-04: relative WB resolution from as-shot not yet implemented"]
fn tc_unit_preset_026_relative_wb_from_as_shot_and_clamp() {
    let _rel = read_valid_preset("v12_wb_relative_warm.literaw-preset.json");
    let _clamp = read_valid_preset("v29_out_of_range_clamp_wb.literaw-preset.json");
    unimplemented!(
        "T-L01-04: resolve relative WB from as-shot 5000K/+5 at t=1.0 (5700K/+10) and t=0.5 \
         (effective T_A), verify idempotence on re-apply, and verify temp_k=60000 clamps to 50000"
    );
}
