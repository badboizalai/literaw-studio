//! Gate DEC-031, mục tiêu thiết kế (Q10), bootstrap theo người, xuất JSON + Markdown.

use std::fmt::Write as _;

use serde::Serialize;

use crate::score::{FaceOutcome, Person, Scored, Stats, aggregate};
use crate::stats::{Rng, percentile, sorted};

/// Số người tối thiểu mỗi nhóm Monk để vào gate (REQ-M03-13).
pub const MIN_PERSONS: usize = 30;
/// Số mẫu bootstrap (plan §5.3).
pub const RESAMPLES: usize = 1000;
/// Gate phát hành: chênh recall tối đa giữa các nhóm (điểm %), DEC-031.
pub const GATE_RECALL_SPREAD_PTS: f64 = 5.0;
/// Mục tiêu thiết kế (Q10).
pub const TARGET_RECALL_SPREAD_PTS: f64 = 2.0;
pub const TARGET_NME_SPREAD_PCT_IOD: f64 = 0.5;

/// Nhóm Monk: (nhãn, thấp, cao).
pub const GROUPS: [(&str, u8, u8); 4] =
    [("1-3", 1, 3), ("4-5", 4, 5), ("6-7", 6, 7), ("8-10", 8, 10)];

#[derive(Debug, Clone, Serialize)]
pub struct Ci {
    pub lo: f64,
    pub hi: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupReport {
    pub group: String,
    pub n_persons: usize,
    pub n_faces: usize,
    /// `ok` hoặc `insufficient_data` (n người < 30).
    pub status: String,
    pub stats: Stats,
    pub recall_all_ci95: Option<Ci>,
    pub nme_mean_ci95_pct_iod: Option<Ci>,
    /// Ngưỡng §5 không đạt (chỉ với nhóm `ok`).
    pub threshold_failures: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Gate {
    /// `pass` | `fail` | `insufficient_data`.
    pub verdict: String,
    pub recall_spread_pts: Option<f64>,
    pub nme_spread_pct_iod: Option<f64>,
    /// Lý do chặn release (DEC-031 / nhóm không đạt §5).
    pub release_blockers: Vec<String>,
    /// Vượt mục tiêu thiết kế: mở issue + QA/PM ký.
    pub design_target_exceeded: Vec<String>,
    pub insufficient_groups: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub seed: u64,
    pub resamples: usize,
    pub n_images: usize,
    pub n_negative_images: usize,
    pub n_persons: usize,
    pub overall: Stats,
    pub precision: Option<f64>,
    pub false_positives_per_100_negative: Option<f64>,
    pub groups: Vec<GroupReport>,
    pub gate: Gate,
}

fn faces_of<'a>(persons: impl IntoIterator<Item = &'a Person>) -> Vec<&'a FaceOutcome> {
    persons.into_iter().flat_map(|p| p.faces.iter()).collect()
}

fn bootstrap(persons: &[&Person], seed: u64, resamples: usize) -> (Option<Ci>, Option<Ci>) {
    if persons.is_empty() {
        return (None, None);
    }
    let mut rng = Rng::new(seed);
    let (mut recalls, mut nmes) = (Vec::new(), Vec::new());
    for _ in 0..resamples {
        let sample: Vec<&Person> = (0..persons.len())
            .map(|_| persons[rng.below(persons.len())])
            .collect();
        let s = aggregate(&faces_of(sample));
        recalls.extend(s.recall_all);
        nmes.extend(s.nme_mean_pct_iod);
    }
    let ci = |v: Vec<f64>| {
        let s = sorted(&v);
        Some(Ci {
            lo: percentile(&s, 0.025)?,
            hi: percentile(&s, 0.975)?,
        })
    };
    (ci(recalls), ci(nmes))
}

/// Ngưỡng §5 spec áp cho từng nhóm đủ dữ liệu.
fn threshold_failures(s: &Stats) -> Vec<String> {
    let mut f = Vec::new();
    let mut min_chk = |name: &str, v: Option<f64>, min: f64| {
        if v.is_some_and(|x| x < min) {
            f.push(format!("{name} < {min}"));
        }
    };
    min_chk("recall IOD>=40", s.recall_ge40, 0.98);
    min_chk("recall IOD 20-40", s.recall_20_40, 0.95);
    let mut max_chk = |name: &str, v: Option<f64>, max: f64| {
        if v.is_some_and(|x| x > max) {
            f.push(format!("{name} > {max}"));
        }
    };
    max_chk("NME mean %IOD", s.nme_mean_pct_iod, 3.5);
    max_chk("NME p95 %IOD", s.nme_p95_pct_iod, 7.0);
    max_chk("NME mắt %IOD", s.nme_eye_pct_iod, 3.0);
    max_chk("NME môi %IOD", s.nme_lips_pct_iod, 3.5);
    max_chk("lỗi mống mắt %IOD", s.iris_err_pct_iod, 2.0);
    f
}

fn spread(v: &[f64]) -> Option<f64> {
    let max = v.iter().copied().max_by(f64::total_cmp)?;
    let min = v.iter().copied().min_by(f64::total_cmp)?;
    Some(max - min)
}

/// Dựng báo cáo từ kết quả chấm.
#[must_use]
pub fn evaluate(scored: &Scored, seed: u64, resamples: usize) -> Report {
    let mut groups = Vec::new();
    for (label, lo, hi) in GROUPS {
        let ps: Vec<&Person> = scored
            .persons
            .iter()
            .filter(|p| (lo..=hi).contains(&p.monk))
            .collect();
        let stats = aggregate(&faces_of(ps.iter().copied()));
        let ok = ps.len() >= MIN_PERSONS;
        let (r_ci, n_ci) = bootstrap(&ps, seed, resamples);
        groups.push(GroupReport {
            group: (*label).to_owned(),
            n_persons: ps.len(),
            n_faces: stats.n_faces,
            status: if ok { "ok" } else { "insufficient_data" }.to_owned(),
            threshold_failures: if ok {
                threshold_failures(&stats)
            } else {
                Vec::new()
            },
            stats,
            recall_all_ci95: r_ci,
            nme_mean_ci95_pct_iod: n_ci,
        });
    }
    let ok: Vec<&GroupReport> = groups.iter().filter(|g| g.status == "ok").collect();
    let recalls: Vec<f64> = ok.iter().filter_map(|g| g.stats.recall_all).collect();
    let nmes: Vec<f64> = ok.iter().filter_map(|g| g.stats.nme_mean_pct_iod).collect();
    let recall_spread = spread(&recalls).map(|x| x * 100.0);
    let nme_spread = spread(&nmes);
    let mut blockers = Vec::new();
    if recall_spread.is_some_and(|x| x > GATE_RECALL_SPREAD_PTS) {
        blockers.push(format!(
            "chênh recall giữa nhóm Monk > {GATE_RECALL_SPREAD_PTS} điểm % (DEC-031)"
        ));
    }
    for g in &ok {
        for t in &g.threshold_failures {
            blockers.push(format!("nhóm Monk {}: {t}", g.group));
        }
    }
    let mut exceeded = Vec::new();
    if recall_spread.is_some_and(|x| x > TARGET_RECALL_SPREAD_PTS) {
        exceeded.push(format!("chênh recall > {TARGET_RECALL_SPREAD_PTS} điểm %"));
    }
    if nme_spread.is_some_and(|x| x > TARGET_NME_SPREAD_PCT_IOD) {
        exceeded.push(format!("chênh NME > {TARGET_NME_SPREAD_PCT_IOD}% IOD"));
    }
    let insufficient: Vec<String> = groups
        .iter()
        .filter(|g| g.status != "ok")
        .map(|g| g.group.clone())
        .collect();
    // Nhóm thiếu dữ liệu không được pass ngầm.
    let verdict = if !blockers.is_empty() {
        "fail"
    } else if !insufficient.is_empty() {
        "insufficient_data"
    } else {
        "pass"
    };
    let all = faces_of(&scored.persons);
    let fp = scored.false_positives_other + scored.false_positives_on_negative;
    let preds = scored.true_positives + fp;
    Report {
        schema_version: 1,
        seed,
        resamples,
        n_images: scored.n_images,
        n_negative_images: scored.n_negative_images,
        n_persons: scored.persons.len(),
        overall: aggregate(&all),
        precision: (preds > 0).then(|| scored.true_positives as f64 / preds as f64),
        false_positives_per_100_negative: (scored.n_negative_images > 0).then(|| {
            scored.false_positives_on_negative as f64 * 100.0 / scored.n_negative_images as f64
        }),
        groups,
        gate: Gate {
            verdict: verdict.to_owned(),
            recall_spread_pts: recall_spread,
            nme_spread_pct_iod: nme_spread,
            release_blockers: blockers,
            design_target_exceeded: exceeded,
            insufficient_groups: insufficient,
        },
    }
}

fn f(v: Option<f64>, scale: f64, digits: usize) -> String {
    v.map_or_else(|| "—".to_owned(), |x| format!("{:.digits$}", x * scale))
}

fn ci(c: Option<&Ci>, scale: f64) -> String {
    c.map_or_else(
        || "—".to_owned(),
        |c| format!("{:.2}–{:.2}", c.lo * scale, c.hi * scale),
    )
}

/// Báo cáo Markdown (chỉ số tổng hợp, không ảnh/đường dẫn).
#[must_use]
pub fn to_markdown(r: &Report) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Báo cáo eval khuôn mặt (M03)\n");
    let _ = writeln!(
        s,
        "Ảnh: {} (negative: {}) · người: {} · bootstrap {} mẫu theo người, seed {}\n",
        r.n_images, r.n_negative_images, r.n_persons, r.resamples, r.seed
    );
    let o = &r.overall;
    let _ = writeln!(s, "## Tổng\n");
    let _ = writeln!(s, "| Chỉ số | Giá trị |\n|---|---|");
    let _ = writeln!(s, "| Recall IOD ≥ 40 | {} % |", f(o.recall_ge40, 100.0, 2));
    let _ = writeln!(
        s,
        "| Recall IOD 20–40 | {} % |",
        f(o.recall_20_40, 100.0, 2)
    );
    let _ = writeln!(s, "| Recall IOD 12–20 | {} % |", f(o.recall_lt20, 100.0, 2));
    let _ = writeln!(s, "| Precision | {} % |", f(r.precision, 100.0, 2));
    let _ = writeln!(
        s,
        "| FP / 100 negative | {} |",
        f(r.false_positives_per_100_negative, 1.0, 2)
    );
    let _ = writeln!(
        s,
        "| NME mean / p95 (%IOD, {} mặt) | {} / {} |",
        o.n_nme_faces,
        f(o.nme_mean_pct_iod, 1.0, 2),
        f(o.nme_p95_pct_iod, 1.0, 2)
    );
    let _ = writeln!(
        s,
        "| NME mắt / môi (%IOD) | {} / {} |",
        f(o.nme_eye_pct_iod, 1.0, 2),
        f(o.nme_lips_pct_iod, 1.0, 2)
    );
    let _ = writeln!(
        s,
        "| Lỗi mống mắt (%IOD) | {} |\n",
        f(o.iris_err_pct_iod, 1.0, 2)
    );
    let _ = writeln!(s, "## Bias theo Monk\n");
    let _ = writeln!(
        s,
        "| Nhóm | n người / n mặt | Recall % (CI95) | NME mean %IOD (CI95) | Ghi chú |\n|---|---|---|---|---|"
    );
    for g in &r.groups {
        let note = if g.status == "ok" {
            if g.threshold_failures.is_empty() {
                "đạt §5".to_owned()
            } else {
                g.threshold_failures.join("; ")
            }
        } else {
            "không đủ dữ liệu".to_owned()
        };
        let _ = writeln!(
            s,
            "| {} | {} / {} | {} ({}) | {} ({}) | {} |",
            g.group,
            g.n_persons,
            g.n_faces,
            f(g.stats.recall_all, 100.0, 2),
            ci(g.recall_all_ci95.as_ref(), 100.0),
            f(g.stats.nme_mean_pct_iod, 1.0, 2),
            ci(g.nme_mean_ci95_pct_iod.as_ref(), 1.0),
            note
        );
    }
    let g = &r.gate;
    let _ = writeln!(s, "\n## Gate\n");
    let _ = writeln!(s, "- Kết luận: **{}**", g.verdict);
    let _ = writeln!(
        s,
        "- Chênh recall max: {} điểm % (gate ≤ {GATE_RECALL_SPREAD_PTS}, mục tiêu ≤ {TARGET_RECALL_SPREAD_PTS})",
        f(g.recall_spread_pts, 1.0, 2)
    );
    let _ = writeln!(
        s,
        "- Chênh NME max: {} %IOD (mục tiêu ≤ {TARGET_NME_SPREAD_PCT_IOD})",
        f(g.nme_spread_pct_iod, 1.0, 2)
    );
    for b in &g.release_blockers {
        let _ = writeln!(s, "- CHẶN RELEASE: {b}");
    }
    for b in &g.design_target_exceeded {
        let _ = writeln!(s, "- Vượt mục tiêu thiết kế (issue + QA/PM ký): {b}");
    }
    for b in &g.insufficient_groups {
        let _ = writeln!(s, "- Nhóm {b}: không đủ dữ liệu (n người < {MIN_PERSONS})");
    }
    s
}
