//! Context Profile resolution (SPEC-R06 `context-defaults.md`).

#![allow(clippy::float_cmp, clippy::unwrap_used, clippy::expect_used)] // exact contract values; test code

use std::{cell::Cell, sync::Once};

use literaw_retouch::guard::{ResolvedContext, Rule, defaults_for, resolve};
use serde_json::{Value, json};

const CATALOG: &str = include_str!("../../../resources/context/profiles.v1.json");

thread_local!(static WARNS: Cell<u32> = const { Cell::new(0) });

/// Counts `warn` events of the calling thread. Global: see the callsite cache race.
struct WarnCounter;

impl tracing::Subscriber for WarnCounter {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if *event.metadata().level() == tracing::Level::WARN {
            WARNS.with(|w| w.set(w.get() + 1));
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

fn warns_during<T>(f: impl FnOnce() -> T) -> (T, u32) {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        tracing::subscriber::set_global_default(WarnCounter).expect("first subscriber");
    });
    WARNS.with(|w| w.set(0));
    let out = f();
    (out, WARNS.with(Cell::get))
}

fn retouch_of(id: &str) -> Value {
    let catalog: Value = serde_json::from_str(CATALOG).unwrap();
    let profiles = catalog["profiles"].as_array().unwrap();
    profiles.iter().find(|p| p["id"] == id).unwrap()["retouch"].clone()
}

fn off_rules(ctx: &ResolvedContext) -> Vec<Rule> {
    assert_eq!(ctx.rules_enabled.len(), 13);
    ctx.rules_enabled
        .iter()
        .filter_map(|(&rule, &on)| (!on).then_some(rule))
        .collect()
}

/// level, [smoothing, face, eye, body, max ΔL], grain.
fn values(ctx: &ResolvedContext) -> (u8, [f32; 5], u8) {
    let l = &ctx.liquify_max_pct;
    (
        ctx.retouch_level,
        [ctx.smoothing_pct, l.face, l.eye, l.body, ctx.max_delta_l],
        ctx.grain_level,
    )
}

/// id, level, [smoothing, face, eye, body, max ΔL], grain.
const TABLE: [(&str, u8, [f32; 5], u8); 15] = [
    ("wedding", 2, [35.0, 4.0, 5.0, 3.0, 8.0], 1),
    ("prewedding", 2, [45.0, 5.0, 6.0, 4.0, 8.0], 1),
    ("graduation", 1, [25.0, 3.0, 4.0, 2.0, 8.0], 1),
    ("corporate", 1, [10.0, 0.0, 0.0, 0.0, 4.0], 0),
    ("beauty_ad", 3, [50.0, 4.0, 5.0, 0.0, 8.0], 0),
    ("fashion", 2, [30.0, 5.0, 6.0, 5.0, 8.0], 2),
    ("street", 0, [0.0, 0.0, 0.0, 0.0, 8.0], 2),
    ("travel", 1, [10.0, 0.0, 0.0, 0.0, 8.0], 1),
    ("food", 0, [0.0, 0.0, 0.0, 0.0, 8.0], 0),
    ("product", 0, [0.0, 0.0, 0.0, 0.0, 8.0], 0),
    ("newborn", 1, [20.0, 0.0, 0.0, 0.0, 8.0], 1),
    ("elderly", 1, [15.0, 2.0, 0.0, 0.0, 8.0], 1),
    ("mens", 1, [15.0, 3.0, 3.0, 0.0, 8.0], 1),
    ("aodai", 1, [30.0, 3.0, 4.0, 3.0, 8.0], 1),
    ("night_neon", 1, [20.0, 2.0, 3.0, 0.0, 8.0], 2),
];

// TC-UNIT-GRD-008
#[test]
fn sixteen_rows_match_the_contract_table() {
    let ((), warns) = warns_during(|| {
        for (id, level, numbers, grain) in TABLE {
            let r = resolve(id, Some(&retouch_of(id)), None);
            assert_eq!(r.invalid_fields, 0, "{id}");
            assert_eq!(r.context.id, id);
            assert_eq!(values(&r.context), (level, numbers, grain), "{id}");
            let off = if id == "night_neon" {
                vec![Rule::G06]
            } else {
                vec![]
            };
            assert_eq!(off_rules(&r.context), off, "{id}");
        }
        // Row 16: `none` follows the level of the operation (default 1).
        for (op, level, smoothing, face, eye) in [
            (None, 1, 20.0, 2.0, 3.0),
            (Some(0), 0, 0.0, 0.0, 0.0),
            (Some(2), 2, 35.0, 4.0, 5.0),
            (Some(3), 3, 50.0, 5.0, 6.0),
            (Some(9), 3, 50.0, 5.0, 6.0),
        ] {
            let r = resolve("none", None, op);
            assert_eq!(r.invalid_fields, 0);
            assert_eq!(r.context.id, "none");
            assert_eq!(
                values(&r.context),
                (level, [smoothing, face, eye, 0.0, 8.0], 0)
            );
            assert_eq!(
                off_rules(&r.context),
                [Rule::G07, Rule::G09, Rule::G10, Rule::G11]
            );
        }
    });
    assert_eq!(warns, 0);
}

// TC-UNIT-GRD-008
#[test]
fn defaults_follow_the_context() {
    let context = |id: &str| resolve(id, Some(&retouch_of(id)), None).context;
    let of = |id: &str| defaults_for(&context(id));

    for (id, level, numbers, _) in TABLE {
        let cap = [0.0, 20.0, 35.0, 50.0][usize::from(level)];
        let amount = of(id).skin.map(|s| f32::from(s.amount));
        assert_eq!(amount, (level > 0).then_some(numbers[0].min(cap)), "{id}");
        assert!(of(id).tone.tone.is_none(), "{id}: tone stays `keep`");
    }

    let street = of("street");
    assert!(street.skin.is_none() && street.blemish.is_none() && street.eyes_teeth.is_none());

    // corporate: R04 at most level 1, tone cap follows max_delta_L (DEC-076).
    assert_eq!(of("corporate").tone_max_delta_l, 4.0);
    assert_eq!(of("wedding").tone_max_delta_l, 6.0);
    assert_eq!(of("wedding").eyes_teeth.unwrap().1.amount, 25);
    assert!(of("newborn").blemish.is_none());
    assert!(of("wedding").blemish.is_some());

    let mut ctx = context("corporate");
    ctx.retouch_level = 3;
    assert_eq!(defaults_for(&ctx).eyes_teeth.unwrap().1.amount, 15);
    // Smoothing is rounded toward zero when written to R01.
    ctx.smoothing_pct = 12.9;
    assert_eq!(defaults_for(&ctx).skin.unwrap().amount, 12);
}

// TC-UNIT-GRD-009
#[test]
fn missing_and_out_of_range_fields_are_repaired_with_a_warning() {
    let mut data = retouch_of("wedding");
    data["liquify_max_pct"]
        .as_object_mut()
        .unwrap()
        .remove("eye");
    data["liquify_max_pct"]["face"] = json!(20);
    let (r, warns) = warns_during(|| resolve("wedding", Some(&data), None));
    assert_eq!(r.context.liquify_max_pct.face, 6.0);
    assert_eq!(r.context.liquify_max_pct.eye, 3.0); // `none`, level 1
    assert_eq!(r.context.liquify_max_pct.body, 3.0);
    assert_eq!((r.invalid_fields, warns), (2, 2));
}

// TC-UNIT-GRD-009
#[test]
fn wrong_types_and_ranges_never_panic() {
    let data = json!({
        "retouch_level_default": 1.5,
        "default_smoothing_pct": -4,
        "liquify_max_pct": "all",
        "grain_level": 99,
        "max_delta_L": null,
        "guard_rules": { "G06": "no", "G99": false, "G08": false },
        "guard_overrides": {
            "G02.trs": 0.5,
            "G03.eye_pct": 99,
            "G10.min_images": 0,
            "G11.grain_amount": "x"
        }
    });
    let (r, warns) = warns_during(|| resolve("graduation", Some(&data), Some(2)));
    // Level and max_delta_L fall back; smoothing and grain are clamped.
    assert_eq!(values(&r.context), (2, [0.0, 4.0, 5.0, 0.0, 8.0], 3));
    assert_eq!(off_rules(&r.context), [Rule::G08]);
    assert_eq!(
        r.context.overrides.into_iter().collect::<Vec<_>>(),
        [
            ("G03.eye_pct".to_owned(), 10.0),
            ("G10.min_images".to_owned(), 1.0)
        ]
    );
    // 7 fields (3 of them liquify parts), 2 rules, 4 overrides.
    assert_eq!((r.invalid_fields, warns), (13, 13));

    for bad in [None, Some(json!(null)), Some(json!([1]))] {
        let (r, warns) = warns_during(|| resolve("wedding", bad.as_ref(), None));
        assert_eq!(values(&r.context), (1, [20.0, 2.0, 3.0, 0.0, 8.0], 0));
        assert_eq!((r.invalid_fields, warns), (1, 1));
    }
}

// TC-UNIT-GRD-009
#[test]
fn unknown_id_resolves_to_none() {
    let data = retouch_of("wedding");
    let (r, warns) = warns_during(|| resolve("studio??", Some(&data), Some(2)));
    assert_eq!(r.context.id, "none");
    assert_eq!(values(&r.context), (2, [35.0, 4.0, 5.0, 0.0, 8.0], 0));
    assert_eq!((r.invalid_fields, warns), (1, 1));
}
