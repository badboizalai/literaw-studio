//! TC-PERF-PRESET-003 (criterion part): P(t) of a preset with ≤ 200 paths takes ≤ 0.5 ms (REQ-L01-24).
//! The plan holds every preset leaf of the schema, so no real preset is larger.

use std::collections::BTreeMap;
use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_core::params::{SourceKind, param_catalog};
use literaw_preset::{ApplyPlan, PresetClass, resolve, rule_of};
use serde_json::{Value, json};

fn full_plan() -> ApplyPlan {
    let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
    for meta in param_catalog(SourceKind::Raw) {
        if rule_of(&meta.path).is_none_or(|r| r.0 == PresetClass::Never) {
            continue;
        }
        let target = meta.max.filter(|_| meta.default.is_number());
        let target = target.map_or(meta.default.clone(), |max| {
            if meta.default.is_f64() {
                json!(max)
            } else {
                #[allow(clippy::cast_possible_truncation)] // small schema bounds
                Value::from(max as i64)
            }
        });
        a.insert(meta.path.clone(), meta.default);
        b.insert(meta.path, target);
    }
    // The most points a curve can have, at different x: the slowest `lerp_points`.
    let curve = |y0: f64| -> Value {
        (0..16)
            .map(|i| json!([f64::from(i) / (15.0 + y0), y0 + f64::from(i) / 30.0]))
            .collect()
    };
    for path in ["/curve/rgb", "/curve/r", "/curve/g", "/curve/b"] {
        a.insert(path.into(), curve(0.0));
        b.insert(path.into(), curve(0.3));
    }
    ApplyPlan {
        preset_id: "bench".into(),
        preset_hash: [0; 32],
        groups: Vec::new(),
        a,
        b,
        wb_a: None,
    }
}

fn bench(c: &mut Criterion) {
    let plan = full_plan();
    eprintln!("resolve: {} paths", plan.b.len());
    for t in [0.8, 2.0] {
        assert!(resolve(&plan, t).is_ok());
        c.bench_function(&format!("resolve_all_leaves_t{t}"), |b| {
            b.iter(|| resolve(black_box(&plan), black_box(t)));
        });
    }
}

criterion_group!(benches, bench);
criterion_main!(benches);
