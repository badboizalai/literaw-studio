//! SPEC-P05 T-P05-22 — Auto tone v0 (REQ-P05-19, AC-P05-13) on SYN-EXP.
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use std::time::{Duration, Instant};

use golden_gen::syn_exp::{ExpCase, SIZE, syn_exp};
use literaw_core::stats::auto_tone::auto_tone;
use serde_json::{Value, json};

fn rgba(case: &ExpCase, gain_ev: f64) -> Vec<[f32; 4]> {
    let g = gain_ev.exp2() as f32;
    case.rgb
        .iter()
        .map(|&[r, gr, b]| [r * g, gr * g, b * g, 0.0])
        .collect()
}

fn ev_of(patch: &Value) -> f64 {
    patch["exposure"]["ev"].as_f64().unwrap()
}

// TC-INT-TONE-003: after the proposed EV, running auto again must find |ℓ_key| ≤ 0.5 EV.
#[test]
fn shifted_exposures_come_back_to_the_key() {
    for case in syn_exp(1).iter().filter(|c| !c.intentional_key) {
        let ev = ev_of(&auto_tone(&rgba(case, 0.0), SIZE, &[], false));
        // Second pass proposes −0.85·ℓ_key of the corrected image.
        let key = -ev_of(&auto_tone(&rgba(case, ev), SIZE, &[], false)) / 0.85;
        assert!(
            key.abs() <= 0.5,
            "scene {} offset {}: ev {ev}, ℓ_key {key}",
            case.scene,
            case.key_ev
        );
    }
}

// TC-INT-TONE-003: intentional low-key.
#[test]
#[ignore = "CHG-0080: infeasible, SYN-EXP low-key has the statistics of an underexposed shot"]
fn intentional_low_key_is_not_pushed_more_than_one_ev() {
    for case in syn_exp(1)
        .iter()
        .filter(|c| c.intentional_key && c.key_ev < 0.0)
    {
        let ev = ev_of(&auto_tone(&rgba(case, 0.0), SIZE, &[], false));
        assert!(ev <= 1.0, "key {}: ev {ev}", case.key_ev);
    }
}

// Measurements quoted by CHG-0080: `cargo test -p literaw-core --test auto_tone -- --nocapture`.
#[test]
fn report_low_key_against_underexposed_twins() {
    for case in syn_exp(1)
        .iter()
        .filter(|c| c.intentional_key || (c.scene < 2 && (-3.0..=-2.0).contains(&c.key_ev)))
    {
        let patch = auto_tone(&rgba(case, 0.0), SIZE, &[], false);
        println!(
            "scene {:2} key {:4} intentional {:5} -> {patch}",
            case.scene, case.key_ev, case.intentional_key
        );
    }
}

// TC-INT-TONE-003: deterministic, ≤ 20 ms on a 24 MP L3 (750×500).
#[test]
fn deterministic_and_within_budget() {
    let image: Vec<[f32; 4]> = syn_exp(1)[0]
        .rgb
        .iter()
        .cycle()
        .take(750 * 500)
        .map(|&[r, g, b]| [r, g, b, 0.0])
        .collect();
    let started = Instant::now();
    let first = auto_tone(&image, 750, &[[100.0, 100.0, 50.0, 50.0]], false);
    let elapsed = started.elapsed();
    let budget = Duration::from_millis(if cfg!(debug_assertions) { 500 } else { 20 });
    assert!(elapsed <= budget, "{elapsed:?}");
    assert_eq!(
        first,
        auto_tone(&image, 750, &[[100.0, 100.0, 50.0, 50.0]], false)
    );
}

// The patch holds only the paths of REQ-P05-19.
#[test]
fn patch_has_only_the_allowed_paths() {
    let image = rgba(&syn_exp(1)[0], 0.0);
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    let patch = auto_tone(&image, SIZE, &[], false);
    assert_eq!(keys(&patch), ["exposure", "tone"]);
    assert_eq!(keys(&patch["exposure"]), ["ev"]);
    assert_eq!(
        keys(&patch["tone"]),
        ["blacks", "contrast", "highlights", "shadows", "whites"]
    );
    assert_eq!(
        auto_tone(&image, SIZE, &[], true)["wb"],
        json!({"mode": "auto"})
    );
    // Nothing usable (all clipped) must not reset the user's sliders.
    assert_eq!(auto_tone(&[[1.0, 1.0, 1.0, 1.0]], 1, &[], false), json!({}));
}
