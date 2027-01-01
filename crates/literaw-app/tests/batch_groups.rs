//! SPEC-U08 T-U08-01: copy group of every params leaf (contracts/copy-groups.md).

use literaw_app::batch::groups::{CopyGroup, copy_group_of};
use literaw_core::params::params_schema;
use serde_json::Value;

fn leaves(root: &Value, node: &Value, path: &str, out: &mut Vec<String>) {
    let target = node["$ref"]
        .as_str()
        .and_then(|r| root.pointer(r.trim_start_matches('#')))
        .unwrap_or(node);
    match target["properties"].as_object() {
        Some(props) => {
            for (key, child) in props {
                leaves(root, child, &format!("{path}/{key}"), out);
            }
        }
        None => out.push(path.to_owned()),
    }
}

/// "Không bao giờ chép" leaves. Brush/`face_ref` masks and hand-painted retouch layers are
/// filtered per item inside `/masks` and `/retouch/layers`, not per path. `ai.*` is matched by prefix.
const NEVER_COPIED: [&str; 6] = [
    "/heal/ops",
    "/demosaic/method",
    "/tone/method",
    "/exposure/hl_reconstruct",
    "/lens/profile_id",
    // Belongs to the image (CHG-0096).
    "/effects/grain/seed",
];

// TC-UNIT-BAT-001: every params leaf is in exactly one group or in the never-copied list.
#[test]
fn every_params_leaf_has_one_group_or_is_never_copied() {
    let root = params_schema();
    let mut all = Vec::new();
    leaves(&root, &root, "", &mut all);
    all.retain(|p| p != "/schema_version");

    for path in &all {
        assert_eq!(
            copy_group_of(path).is_none(),
            path.starts_with("/ai/") || NEVER_COPIED.contains(&path.as_str()),
            "{path}: unclassified leaf or wrong never-copied status"
        );
    }
    for path in NEVER_COPIED {
        assert!(all.iter().any(|p| p == path), "stale entry {path}");
    }
}

// TC-UNIT-BAT-001: the table of copy-groups.md, including the split of preset `never` leaves.
#[test]
fn paths_map_to_the_contract_groups() {
    use CopyGroup::{Color, Crop, CropAspect, Detail, Effects, Look, Masks, Optics, Tone, Wb};
    for (path, group) in [
        ("/exposure/ev", Tone),
        ("/presence/dehaze", Tone),
        ("/presence/skin_protect", Color),
        ("/look/lut_id", Look),
        ("/denoise/mode", Detail),
        ("/effects/grain/amount", Effects),
        ("/wb/temp_k", Wb),
        ("/lens/enable", Optics),
        ("/geometry/crop/aspect", CropAspect),
        ("/geometry/crop/angle", Crop),
        ("/geometry/rotate", Crop),
        ("/geometry/flip_h", Crop),
        ("/geometry/perspective/scale", Crop),
        ("/masks", Masks),
        ("/retouch/layers", CopyGroup::Retouch),
    ] {
        assert_eq!(copy_group_of(path), Some(group), "{path}");
    }
    assert_eq!(copy_group_of("/nope"), None);
    assert_eq!(copy_group_of("exposure/ev"), None);
}

// TC-UNIT-BAT-001: default ticks of DEC-105 (WB on, unlike presets).
#[test]
fn default_groups_follow_dec_105() {
    use CopyGroup::{
        Color, Crop, CropAspect, Detail, Effects, Liquify, Look, Masks, Optics, Retouch, Tone, Wb,
    };
    for group in [Tone, Color, Look, Detail, Effects, Wb, Optics] {
        assert!(group.selected_by_default(), "{group:?}");
    }
    for group in [CropAspect, Crop, Masks, Retouch, Liquify] {
        assert!(!group.selected_by_default(), "{group:?}");
    }
}
