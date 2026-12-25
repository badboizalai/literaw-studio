//! SPEC-L01 T-L01-07: root skin protection when building Amount target B.
#![allow(clippy::expect_used)]

use literaw_preset::{ApplyPlan, PresetFile, PresetGroup, load_preset, resolve};
use literaw_preset::{apply_skin_protect, needs_pack_skin_protect_warning};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const STRENGTH: &str = "/look/skin_protect";
const SCOPE: &str = "/look/skin_protect_scope";
const PRESENCE: &str = "/presence/skin_protect";

fn fixture() -> PresetFile {
    load_preset(include_bytes!(
        "fixtures/valid/v32_duplicate_skin_protect_in_params.literaw-preset.json"
    ))
    .expect("valid preset fixture")
    .file
}

// TC-UNIT-PRESET-024 (AC-L01-06, REQ-L01-10/11)
#[test]
fn root_value_controls_only_the_selected_groups() {
    use PresetGroup::{Color, Look, Tone};

    let mut preset = fixture();
    for strength in [Some(60), Some(0), None] {
        preset.skin_protect = strength;
        for (groups, expected) in [
            (&[Color][..], (strength, strength == Some(60))),
            (&[Look][..], (strength, false)),
            (&[Color, Look][..], (strength, strength == Some(60))),
            (&[Tone][..], (None, false)),
            (&[][..], (None, false)),
        ] {
            let mut b = BTreeMap::from([("/exposure/ev".to_owned(), json!(1.0))]);
            for path in [STRENGTH, PRESENCE, SCOPE] {
                b.insert(
                    path.to_owned(),
                    preset
                        .params
                        .pointer(path)
                        .expect("fixture duplicate")
                        .clone(),
                );
            }
            let mut ignored_paths = vec!["/unknown".to_owned()];
            apply_skin_protect(&preset, groups, &mut b, &mut ignored_paths);
            ignored_paths.sort_unstable();

            assert_eq!(b.remove("/exposure/ev"), Some(json!(1.0)));
            assert_eq!(b.remove(STRENGTH), expected.0.map(Value::from));
            assert_eq!(b.remove(PRESENCE), expected.1.then_some(Value::Bool(true)));
            assert_eq!(b.remove(SCOPE), expected.1.then(|| "color_stack".into()));
            assert!(b.is_empty());
            assert_eq!(ignored_paths, [STRENGTH, SCOPE, PRESENCE, "/unknown"]);
        }
    }
}

// TC-UNIT-PRESET-024
#[test]
fn generated_paths_follow_amount_rules() {
    let preset = fixture();
    let mut b = BTreeMap::new();
    let mut ignored_paths = Vec::new();
    let groups = vec![PresetGroup::Color];
    apply_skin_protect(&preset, &groups, &mut b, &mut ignored_paths);
    assert_eq!(ignored_paths.len(), 3);

    let plan = ApplyPlan {
        preset_id: preset.id,
        preset_hash: [0; 32],
        groups,
        a: BTreeMap::from([
            (STRENGTH.to_owned(), json!(20)),
            (SCOPE.to_owned(), json!("lut")),
            (PRESENCE.to_owned(), json!(false)),
        ]),
        b,
        wb_a: None,
    };
    for (t, strength, scope, presence) in [
        (0.0, 20, "lut", false),
        (0.5, 40, "color_stack", true),
        (1.0, 60, "color_stack", true),
        (2.0, 60, "color_stack", true),
    ] {
        assert_eq!(
            resolve(&plan, t).expect("valid Amount plan"),
            json!({
                "look": {"skin_protect": strength, "skin_protect_scope": scope},
                "presence": {"skin_protect": presence},
            })
        );
    }
}

// TC-UNIT-PRESET-024
#[test]
fn pack_warning_requires_positive_root_value_for_color_or_look() {
    use PresetGroup::{Color, Look, Tone};

    let mut preset = fixture();
    for group in [Color, Look, Tone] {
        preset.groups = vec![group];
        for strength in [None, Some(0), Some(1)] {
            preset.skin_protect = strength;
            assert_eq!(
                needs_pack_skin_protect_warning(&preset),
                group != Tone && strength != Some(1)
            );
        }
    }
}
