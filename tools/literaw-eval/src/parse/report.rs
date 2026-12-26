use std::collections::BTreeMap;
use std::fmt::Write as _;

use literaw_eval::stats::{Rng, mean, percentile};
use serde::Serialize;

use super::metrics::{Scores, iou_key};
use super::{Capability, Provider, Subject};

const RESAMPLES: usize = 1000;
const MIN_MONK_PEOPLE: usize = 30;
const MIN_ASIAN_IMAGES: usize = 200;
const GROUPS: [&str; 4] = ["1-3", "4-5", "6-7", "8-10"];
const RESOLUTIONS: [&str; 2] = ["mask_res", "full_res"];

pub(super) struct Sample<'a> {
    pub subject: &'a Subject,
    pub mask_res: Scores,
    pub full_res: Scores,
}

#[derive(Serialize)]
struct Estimate {
    people: usize,
    #[serde(rename = "estimate")]
    point: f64,
    ci95: [f64; 2],
}

#[derive(Default, Serialize)]
struct Class {
    iou: Option<Estimate>,
    soft_iou: Option<Estimate>,
    boundary_f: Option<Estimate>,
}

#[derive(Default, Serialize)]
struct Resolution {
    classes: BTreeMap<String, Class>,
    parts_miou: Option<Estimate>,
    leakage: Option<Estimate>,
}

#[derive(Serialize)]
struct Aggregate {
    images: usize,
    people: usize,
    status: &'static str,
    mask_res: Resolution,
    full_res: Resolution,
}

#[derive(Serialize)]
struct Bias {
    groups: usize,
    gap: Option<f64>,
    ci95: Option<[f64; 2]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    Pass,
    Insufficient,
    Fail,
}

impl Verdict {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Insufficient => "không đủ dữ liệu",
            Self::Fail => "fail",
        }
    }

    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Fail, _) | (_, Self::Fail) => Self::Fail,
            (Self::Insufficient, _) | (_, Self::Insufficient) => Self::Insufficient,
            _ => Self::Pass,
        }
    }
}

#[derive(Serialize)]
struct Check {
    scope: String,
    resolution: &'static str,
    metric: String,
    limit: f64,
    comparison: &'static str,
    measured: Option<f64>,
    verdict: Verdict,
}

#[derive(Serialize)]
struct Gate {
    verdict: Verdict,
    design_target: Verdict,
    ship_checks: Vec<Check>,
    design_checks: Vec<Check>,
}

#[derive(Serialize)]
pub(super) struct Report {
    capability: Capability,
    provider: Provider,
    seed: u64,
    resamples: usize,
    overall: Aggregate,
    asian: Aggregate,
    monk: BTreeMap<&'static str, Aggregate>,
    slices: BTreeMap<&'static str, BTreeMap<String, Aggregate>>,
    bias: BTreeMap<&'static str, BTreeMap<String, Bias>>,
    gate: Gate,
}

type People = BTreeMap<String, Vec<f64>>;

fn people_metrics(samples: &[&Sample<'_>], full: bool) -> People {
    let mut by_metric = BTreeMap::<_, BTreeMap<_, (f64, usize)>>::new();
    for sample in samples {
        let scores = if full {
            &sample.full_res
        } else {
            &sample.mask_res
        };
        for (key, &value) in scores {
            let (sum, count) = by_metric
                .entry(key.clone())
                .or_default()
                .entry(&sample.subject.person_id)
                .or_default();
            *sum += value;
            *count += 1;
        }
    }
    by_metric
        .into_iter()
        .map(|(key, people)| {
            (
                key,
                people
                    .into_values()
                    .map(|(sum, count)| sum / count as f64)
                    .collect(),
            )
        })
        .collect()
}

fn bootstrap_mean(values: &[f64], rng: &mut Rng) -> f64 {
    (0..values.len())
        .map(|_| values[rng.below(values.len())])
        .sum::<f64>()
        / values.len() as f64
}

fn interval(mut values: Vec<f64>) -> Option<[f64; 2]> {
    values.sort_by(f64::total_cmp);
    Some([percentile(&values, 0.025)?, percentile(&values, 0.975)?])
}

fn estimate(values: &[f64], rng: &mut Rng) -> Option<Estimate> {
    let estimate = mean(values)?;
    let ci95 = interval(
        (0..RESAMPLES)
            .map(|_| bootstrap_mean(values, rng))
            .collect(),
    )?;
    Some(Estimate {
        people: values.len(),
        point: estimate,
        ci95,
    })
}

fn summarize(metrics: &People, rng: &mut Rng) -> Resolution {
    let mut resolution = Resolution::default();
    for (key, values) in metrics {
        let value = estimate(values, rng);
        match key.as_str() {
            "leakage" => resolution.leakage = value,
            "parts_miou" => resolution.parts_miou = value,
            _ => {
                if let Some((class, metric)) = key.split_once('.') {
                    let entry = resolution.classes.entry(class.into()).or_default();
                    match metric {
                        "iou" => entry.iou = value,
                        "soft_iou" => entry.soft_iou = value,
                        "boundary_f" => entry.boundary_f = value,
                        _ => {}
                    }
                }
            }
        }
    }
    resolution
}

fn aggregate(
    samples: &[&Sample<'_>],
    [mask, full]: &[People; 2],
    min: usize,
    rng: &mut Rng,
) -> Aggregate {
    let people = samples
        .iter()
        .map(|s| &s.subject.person_id)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    Aggregate {
        images: samples.len(),
        people,
        status: if people >= min {
            "đã đo"
        } else {
            "không đủ dữ liệu"
        },
        mask_res: summarize(mask, rng),
        full_res: summarize(full, rng),
    }
}

fn by_resolution(samples: &[&Sample<'_>]) -> [People; 2] {
    [
        people_metrics(samples, false),
        people_metrics(samples, true),
    ]
}

fn monk_group(monk: u8) -> &'static str {
    match monk {
        1..=3 => GROUPS[0],
        4..=5 => GROUPS[1],
        6..=7 => GROUPS[2],
        _ => GROUPS[3],
    }
}

fn spread(values: impl Iterator<Item = f64>) -> f64 {
    let (min, max) = values.fold((1.0_f64, 0.0_f64), |(min, max), value| {
        (min.min(value), max.max(value))
    });
    max - min
}

fn bias(groups: &[&People], rng: &mut Rng) -> BTreeMap<String, Bias> {
    use std::collections::BTreeSet;
    let classes: BTreeSet<_> = groups
        .iter()
        .flat_map(|group| group.keys().filter_map(|key| key.strip_suffix(".iou")))
        .collect();
    classes
        .into_iter()
        .map(|class| {
            let key = iou_key(class);
            let values: Vec<_> = groups.iter().filter_map(|g| g.get(&key)).collect();
            let (gap, ci95) = if values.len() < 2 {
                (None, None)
            } else {
                let gap = spread(values.iter().filter_map(|v| mean(v)));
                let ci = interval(
                    (0..RESAMPLES)
                        .map(|_| spread(values.iter().map(|v| bootstrap_mean(v, rng))))
                        .collect(),
                );
                (Some(gap), ci)
            };
            (
                class.to_owned(),
                Bias {
                    groups: values.len(),
                    gap,
                    ci95,
                },
            )
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Threshold {
    floor: f64,
    target: f64,
    upper: bool,
    full_only: bool,
}

fn thresholds(capability: Capability) -> BTreeMap<String, Threshold> {
    let mut ious = vec![
        (
            "face_skin",
            match capability {
                Capability::Full => (0.85, 0.90),
                Capability::Reduced => (0.85, 0.85),
                Capability::Basic => (0.80, 0.80),
            },
        ),
        (
            "skin_all",
            if capability == Capability::Basic {
                (0.80, 0.80)
            } else {
                (0.85, 0.88)
            },
        ),
        ("eyes", (0.75, 0.85)),
        ("iris", (0.75, 0.85)),
        ("brows", (0.65, 0.85)),
        ("lips", (0.80, 0.85)),
        ("mouth_inner", (0.70, 0.80)),
        ("teeth", (0.70, 0.85)),
    ];
    if capability != Capability::Basic {
        ious.push(("body_skin", (0.80, 0.85)));
    }
    if capability == Capability::Full {
        ious.extend([("hair", (0.80, 0.85)), ("clothes", (0.75, 0.85))]);
    }
    let mut thresholds: BTreeMap<_, _> = ious
        .into_iter()
        .map(|(class, (floor, target))| {
            (
                iou_key(class),
                Threshold {
                    floor,
                    target,
                    upper: false,
                    full_only: false,
                },
            )
        })
        .collect();
    thresholds.insert(
        "parts_miou".into(),
        Threshold {
            floor: 0.75,
            target: 0.85,
            upper: false,
            full_only: false,
        },
    );
    thresholds.insert(
        "leakage".into(),
        Threshold {
            floor: 0.02,
            target: 0.01,
            upper: true,
            full_only: false,
        },
    );
    thresholds.insert(
        "face_skin.boundary_f".into(),
        Threshold {
            floor: 0.80,
            target: 0.85,
            upper: false,
            full_only: true,
        },
    );
    if capability == Capability::Full {
        thresholds.insert(
            "hair.boundary_f".into(),
            Threshold {
                floor: 0.70,
                target: 0.80,
                upper: false,
                full_only: true,
            },
        );
    }
    thresholds
}

fn check(
    scope: &str,
    resolution: &'static str,
    metric: &str,
    measured: Option<f64>,
    limit: f64,
    upper: bool,
) -> Check {
    // Inclusive thresholds allow for the last bit of floating-point roundoff.
    let verdict = match measured {
        None => Verdict::Insufficient,
        Some(v) if (if upper { v - limit } else { limit - v }) <= 1e-12 => Verdict::Pass,
        Some(_) => Verdict::Fail,
    };
    Check {
        scope: scope.to_owned(),
        resolution,
        metric: metric.to_owned(),
        limit,
        comparison: if upper { "<=" } else { ">=" },
        measured,
        verdict,
    }
}

fn side_group(class: &str) -> Option<&'static str> {
    match class {
        "eye_l" | "eye_r" => Some("eyes"),
        "iris_l" | "iris_r" => Some("iris"),
        "brow_l" | "brow_r" => Some("brows"),
        "lip_upper" | "lip_lower" => Some("lips"),
        _ => None,
    }
}

fn quality_checks(
    checks: &mut Vec<Check>,
    scope: &str,
    data: &[People; 2],
    thresholds: &BTreeMap<String, Threshold>,
    target: bool,
) {
    for (index, (name, metrics)) in RESOLUTIONS.into_iter().zip(data).enumerate() {
        for (key, threshold) in thresholds {
            if !threshold.full_only || index == 1 {
                checks.push(check(
                    scope,
                    name,
                    key,
                    metrics.get(key).and_then(|v| mean(v)),
                    if target {
                        threshold.target
                    } else {
                        threshold.floor
                    },
                    threshold.upper,
                ));
            }
        }
        for (key, values) in metrics {
            if let Some(group) = key.strip_suffix(".iou").and_then(side_group) {
                let threshold = thresholds[&iou_key(group)];
                checks.push(check(
                    scope,
                    name,
                    key,
                    mean(values),
                    if target {
                        threshold.target
                    } else {
                        threshold.floor
                    },
                    false,
                ));
            }
        }
    }
}

fn verdict(checks: &[Check]) -> Verdict {
    checks
        .iter()
        .fold(Verdict::Pass, |acc, item| acc.and(item.verdict))
}

fn summarize_slices(
    samples: &[Sample<'_>],
    rng: &mut Rng,
) -> BTreeMap<&'static str, BTreeMap<String, Aggregate>> {
    let mut strata: BTreeMap<_, BTreeMap<String, Vec<_>>> = BTreeMap::new();
    for sample in samples {
        let s = sample.subject;
        for (dimension, value) in [
            ("lighting", &s.lighting),
            ("gender", &s.gender),
            ("age", &s.age),
            ("makeup", &s.makeup),
        ] {
            if let Some(value) = value {
                strata
                    .entry(dimension)
                    .or_default()
                    .entry(value.clone())
                    .or_default()
                    .push(sample);
            }
        }
    }
    strata
        .into_iter()
        .map(|(dimension, groups)| {
            (
                dimension,
                groups
                    .into_iter()
                    .map(|(key, selected)| {
                        let report = aggregate(&selected, &by_resolution(&selected), 1, rng);
                        (key, report)
                    })
                    .collect(),
            )
        })
        .collect()
}

fn bias_checks(
    eligible: &BTreeMap<&str, [People; 2]>,
    ship_checks: &mut Vec<Check>,
    design_checks: &mut Vec<Check>,
    rng: &mut Rng,
) -> BTreeMap<&'static str, BTreeMap<String, Bias>> {
    let mut bias_by_resolution = BTreeMap::new();
    for (i, resolution) in RESOLUTIONS.into_iter().enumerate() {
        let group_metrics: Vec<_> = eligible.values().map(|metrics| &metrics[i]).collect();
        let gaps = bias(&group_metrics, rng);
        for (class, entry) in &gaps {
            let key = iou_key(class);
            // A known gap can fail even when another group lacks measurements.
            let gap_check = |limit| {
                let mut result = check("Monk", resolution, &key, entry.gap, limit, true);
                if entry.groups < GROUPS.len() && result.verdict != Verdict::Fail {
                    result.verdict = Verdict::Insufficient;
                }
                result
            };
            ship_checks.push(gap_check(0.05));
            design_checks.push(gap_check(
                if ["face_skin", "skin_all"].contains(&class.as_str()) {
                    0.03
                } else {
                    0.05
                },
            ));
        }
        for class in ["face_skin", "skin_all"] {
            if !gaps.contains_key(class) {
                design_checks.push(check("Monk", resolution, &iou_key(class), None, 0.03, true));
            }
        }
        bias_by_resolution.insert(resolution, gaps);
    }

    bias_by_resolution
}

pub(super) fn evaluate(
    samples: &[Sample<'_>],
    capability: Capability,
    provider: Provider,
    seed: u64,
) -> Report {
    let mut rng = Rng::new(seed);
    let all: Vec<_> = samples.iter().collect();
    let overall = aggregate(&all, &by_resolution(&all), 1, &mut rng);
    let asian_samples: Vec<_> = samples
        .iter()
        .filter(|s| s.subject.cohort == "asian")
        .collect();
    let asian_metrics = by_resolution(&asian_samples);
    let asian = aggregate(&asian_samples, &asian_metrics, 1, &mut rng);

    let mut monk = BTreeMap::new();
    let mut eligible = BTreeMap::new();
    let thresholds = thresholds(capability);
    let mut ship_checks = vec![check(
        "asian",
        "",
        "images",
        Some(asian.images as f64),
        MIN_ASIAN_IMAGES as f64,
        false,
    )];
    // A small set is useful for diagnostics, but is insufficient for a release decision.
    if asian.images < MIN_ASIAN_IMAGES {
        ship_checks[0].verdict = Verdict::Insufficient;
    }
    let mut design_checks = Vec::new();
    quality_checks(
        &mut ship_checks,
        "asian",
        &asian_metrics,
        &thresholds,
        false,
    );
    if capability == Capability::Full {
        quality_checks(
            &mut design_checks,
            "asian",
            &asian_metrics,
            &thresholds,
            true,
        );
    }
    for group in GROUPS {
        let selected: Vec<_> = samples
            .iter()
            .filter(|s| monk_group(s.subject.monk) == group)
            .collect();
        let metrics = by_resolution(&selected);
        let aggregate = aggregate(&selected, &metrics, MIN_MONK_PEOPLE, &mut rng);
        let mut coverage = check(
            group,
            "",
            "people",
            Some(aggregate.people as f64),
            MIN_MONK_PEOPLE as f64,
            false,
        );
        if aggregate.people >= MIN_MONK_PEOPLE {
            quality_checks(&mut ship_checks, group, &metrics, &thresholds, false);
            eligible.insert(group, metrics);
        } else {
            coverage.verdict = Verdict::Insufficient;
        }
        ship_checks.push(coverage);
        monk.insert(group, aggregate);
    }
    let bias = bias_checks(&eligible, &mut ship_checks, &mut design_checks, &mut rng);
    Report {
        overall,
        asian,
        monk,
        slices: summarize_slices(samples, &mut rng),
        bias,
        capability,
        provider,
        seed,
        resamples: RESAMPLES,
        gate: Gate {
            verdict: verdict(&ship_checks),
            design_target: verdict(&design_checks),
            ship_checks,
            design_checks,
        },
    }
}

fn estimate_text(value: Option<&Estimate>) -> String {
    value.map_or_else(
        || "—".into(),
        |e| {
            let [lo, hi] = e.ci95;
            format!("{:.3} [{lo:.3}, {hi:.3}] (n={})", e.point, e.people)
        },
    )
}

fn write_aggregate(out: &mut String, name: &str, aggregate: &Aggregate) {
    let _ = writeln!(
        out,
        "\n### {name}\n\n{} ảnh, {} người · {}\n",
        aggregate.images, aggregate.people, aggregate.status
    );
    let _ = writeln!(
        out,
        "| Lưới | Lớp/chỉ số | IoU / giá trị | Soft-IoU | Boundary-F |\n|---|---|---|---|---|"
    );
    for (name, res) in RESOLUTIONS
        .into_iter()
        .zip([&aggregate.mask_res, &aggregate.full_res])
    {
        for (class, scores) in &res.classes {
            let _ = writeln!(
                out,
                "| {name} | {class} | {} | {} | {} |",
                estimate_text(scores.iou.as_ref()),
                estimate_text(scores.soft_iou.as_ref()),
                estimate_text(scores.boundary_f.as_ref())
            );
        }
        for (metric, value) in [("mIoU bộ phận", &res.parts_miou), ("Leakage", &res.leakage)] {
            let _ = writeln!(
                out,
                "| {name} | {metric} | {} | — | — |",
                estimate_text(value.as_ref())
            );
        }
    }
}

impl Report {
    pub fn verdict(&self) -> &'static str {
        self.gate.verdict.as_str()
    }

    pub fn markdown(&self) -> String {
        let mut out = format!(
            "# Đánh giá parsing M04\n\nCấp {:?} · Provider {:?} · Seed {} · {} mẫu bootstrap theo người\n\nGate tự động **{}** · Mục tiêu thiết kế **{}**\n",
            self.capability,
            self.provider,
            self.seed,
            self.resamples,
            self.verdict(),
            self.gate.design_target.as_str()
        );
        write_aggregate(&mut out, "Toàn bộ", &self.overall);
        write_aggregate(&mut out, "Bộ eval người Á", &self.asian);
        for (group, aggregate) in &self.monk {
            write_aggregate(&mut out, &format!("Monk {group}"), aggregate);
        }
        for (dimension, slices) in &self.slices {
            for (slice, aggregate) in slices {
                write_aggregate(&mut out, &format!("{dimension} / {slice}"), aggregate);
            }
        }
        let _ = writeln!(
            out,
            "\n## Chênh lệch IoU giữa nhóm Monk\n\n| Lưới | Lớp | Nhóm có số đo | Chênh lệch [CI95] |\n|---|---|---|---|"
        );
        for (resolution, classes) in &self.bias {
            for (class, bias) in classes {
                let gap = bias.gap.zip(bias.ci95).map_or_else(
                    || "—".into(),
                    |(v, [lo, hi])| format!("{v:.3} [{lo:.3}, {hi:.3}]"),
                );
                let _ = writeln!(out, "| {resolution} | {class} | {} | {gap} |", bias.groups);
            }
        }
        let _ = writeln!(out, "\n## Kiểm tra chưa đạt hoặc thiếu dữ liệu\n");
        for (kind, checks) in [
            ("Gate", &self.gate.ship_checks),
            ("Thiết kế", &self.gate.design_checks),
        ] {
            for c in checks.iter().filter(|c| c.verdict != Verdict::Pass) {
                let value = c.measured.map_or_else(|| "—".into(), |v| format!("{v:.3}"));
                let _ = writeln!(
                    out,
                    "- {kind} / {} {} {} · {value} ({} {}) · {}",
                    c.scope,
                    c.resolution,
                    c.metric,
                    c.comparison,
                    c.limit,
                    c.verdict.as_str()
                );
            }
        }
        if self.gate.design_target == Verdict::Fail {
            let _ = writeln!(
                out,
                "\nTheo REQ-M04-15, QA và PM rà soát issue nếu chênh lệch Monk vượt mục tiêu thiết kế."
            );
        }
        out
    }
}
