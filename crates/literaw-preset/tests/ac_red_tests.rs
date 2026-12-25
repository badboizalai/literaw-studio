#![allow(clippy::expect_used)]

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
