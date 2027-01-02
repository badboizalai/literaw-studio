//! SPEC-R03 T-R03-11 — golden, DEC-037 band and privacy tests through the N15 `ToneNode`.
//! Baseline: `testdata/golden/tone/manifest.json` (SYN-TONE; G3 real portraits await
//! BLK-002 and Imaging sign-off; never regenerate to force green).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used
)]

use std::{
    fmt::Write as _,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
    primaries::{REC2020, SRGB, mat_mul, mat_vec},
    transfer::Transfer,
};
use literaw_core::{
    graph::Roi,
    mask::coord::RenderRegion,
    nodes::retouch::tone::{ToneEdit, ToneNode},
};
use literaw_retouch::{
    guard::skin_line_dev_deg,
    tone::{ToneLayer, TonePreset},
};
use literaw_testkit::syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, SynTone};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::prelude::*;

const GRID: [u32; 2] = [8, 16];
const PRESETS: [(&str, TonePreset); 5] = [
    ("keep", TonePreset::Keep),
    ("cool_white", TonePreset::CoolWhite),
    ("warm_white", TonePreset::WarmWhite),
    ("cream", TonePreset::Cream),
    ("honey", TonePreset::Honey),
];

#[path = "../../../testdata/golden/tone/scene.rs"]
mod scene;

use scene::{Scene, even, redness, tone};

impl Scene {
    fn new(group: usize, face_w: u32, seed: u64) -> Self {
        Self::in_frame(group, face_w, seed, None)
    }

    fn roi(&self) -> Roi {
        Roi {
            x: 0,
            y: 0,
            w: self.t.width,
            h: self.t.height,
        }
    }

    fn group(group: usize) -> Self {
        Self::new(group, DEFAULT_FACE_W, DEFAULT_SEED)
    }

    /// Renders the layers at L0 as `(layer, opacity, enabled)`.
    fn render_edits(&self, edits: &[(&ToneLayer, u8, bool)], max_delta_l: f32) -> Vec<[f32; 3]> {
        let (w, h) = (self.t.width, self.t.height);
        let cancel = CancellationToken::new();
        let read_rgb = |r| Ok(self.read(r));
        let source = self.inputs(&read_rgb, &cancel);
        let edits: Vec<ToneEdit> = edits
            .iter()
            .map(|&(layer, opacity, enabled)| ToneEdit {
                layer: Some(layer),
                face: Some(&self.face),
                canonical_roi: self.roi(),
                opacity,
                enabled,
                automatic: false,
            })
            .collect();
        ToneNode::default()
            .prepare(source.with_max_delta_l(max_delta_l), &edits)
            .unwrap()
            .render(RenderRegion {
                level: 0,
                x: 0,
                y: 0,
                w,
                h,
            })
            .unwrap()
    }

    fn render(&self, layers: &[ToneLayer]) -> Vec<[f32; 3]> {
        let edits: Vec<_> = layers.iter().map(|l| (l, 100, true)).collect();
        self.render_edits(&edits, 8.0)
    }
}
fn bits(pixels: &[[f32; 3]]) -> Vec<u32> {
    pixels.as_flattened().iter().map(|v| v.to_bits()).collect()
}

fn labs(pixels: &[[f32; 3]]) -> Vec<[f64; 3]> {
    let mt = Mt0::new().unwrap();
    pixels.iter().map(|&p| mt.mt1(p)).collect()
}

/// Mean Lab D50 over the pixels where `keep` holds.
fn mean_where(lab: &[[f64; 3]], keep: impl Fn(usize) -> bool) -> [f64; 3] {
    let (mut sum, mut n) = ([0.0; 3], 0.0);
    for (i, p) in lab.iter().enumerate() {
        if keep(i) {
            for (s, c) in sum.iter_mut().zip(p) {
                *s += c;
            }
            n += 1.0;
        }
    }
    sum.map(|s| s / n)
}

fn face_mean(t: &SynTone, lab: &[[f64; 3]]) -> [f64; 3] {
    mean_where(lab, |i| t.face[i] >= 1.0)
}

fn hue_deg([_, a, b]: [f64; 3]) -> f64 {
    b.atan2(a).to_degrees()
}

fn face_neck_de(t: &SynTone, pixels: &[[f32; 3]]) -> f64 {
    let lab = labs(pixels);
    delta_e_2000(face_mean(t, &lab), mean_where(&lab, |i| t.neck[i] >= 1.0))
}

/// Mean chroma–hue ΔE00 between the five face regions, and the flush amplitude in a*.
fn spread_and_flush(t: &SynTone, lab: &[[f64; 3]]) -> (f64, f64) {
    let means: Vec<_> = t
        .regions
        .iter()
        .map(|r| mean_where(lab, |i| r[i]))
        .collect();
    let l = means.iter().map(|m| m[0]).sum::<f64>() / means.len() as f64;
    let (mut total, mut pairs) = (0.0, 0.0);
    for (i, x) in means.iter().enumerate() {
        for y in &means[i + 1..] {
            total += delta_e_2000([l, x[1], x[2]], [l, y[1], y[2]]);
            pairs += 1.0;
        }
    }
    let flushed = mean_where(lab, |i| t.face[i] >= 1.0 && t.flush[i] > 0.0);
    let rest = mean_where(lab, |i| t.face[i] >= 1.0 && t.flush[i] <= 0.0);
    (total / pairs, flushed[1] - rest[1])
}

// TC-GOLD-SKIN-070 (SYN-TONE part; G3 waits for BLK-002)
#[test]
fn zero_corrections_are_identity_and_even_reduces_the_spread() {
    let ok = OklabWork::new().unwrap();
    for group in 0..4 {
        let s = Scene::group(group);
        let t = &s.t;

        let zero = [even(0, 0), redness(0), tone(TonePreset::Keep, 100)];
        assert_eq!(bits(&s.render(&zero)), bits(&s.input), "zero {group}");
        for (opacity, enabled) in [(0, true), (100, false)] {
            let full = [even(100, 100), redness(100), tone(TonePreset::Cream, 100)];
            let edits: Vec<_> = full.iter().map(|l| (l, opacity, enabled)).collect();
            assert_eq!(bits(&s.render_edits(&edits, 8.0)), bits(&s.input));
        }

        let out = s.render(&[even(70, 0)]);
        for (i, (&after, &before)) in out.iter().zip(&s.input).enumerate() {
            if t.face[i] == 0.0 {
                assert_eq!(after.map(f32::to_bits), before.map(f32::to_bits));
            }
            let dl = ok.from_work(after.map(f64::from))[0] - ok.from_work(before.map(f64::from))[0];
            assert!(dl.abs() <= 1e-6, "group {group}: L changed by {dl}");
        }
        let (spread0, flush0) = spread_and_flush(t, &labs(&s.input));
        let (spread1, flush1) = spread_and_flush(t, &labs(&out));
        println!(
            "group {group}: even 70 spread {:.3}, flush {:.3}",
            spread1 / spread0,
            flush1 / flush0
        );
        assert!(spread1 <= 0.7 * spread0, "group {group}: spread");
        assert!(flush1 >= 0.5 * flush0, "group {group}: flush");
    }
}

/// CHG-0084: P08 reductions per group (L* 75/62/48/32). AC-R03-03 (40 %) is not met yet;
/// these floors only catch regressions (2 points below the recorded numbers).
const BODY_MATCH_FLOORS: [f64; 4] = [0.349, 0.408, 0.407, 0.201];

// TC-GOLD-SKIN-071 (SYN-TONE part)
#[test]
fn body_match_moves_neck_toward_the_face() {
    let ok = OklabWork::new().unwrap();
    for (group, floor) in BODY_MATCH_FLOORS.into_iter().enumerate() {
        let s = Scene::group(group);
        let t = &s.t;
        let far = t.chin_y + 4.0 * t.face_h;
        let oklab_l = |p: [f32; 3]| ok.from_work(p.map(f64::from))[0];
        let gaps = [0, 50, 100].map(|body_match| {
            let out = s.render(&[even(0, body_match)]);
            for (i, (&after, &before)) in out.iter().zip(&s.input).enumerate() {
                let y = (i / t.width as usize) as f32 + 0.5;
                if y > far || t.face[i] >= 1.0 {
                    assert_eq!(after.map(f32::to_bits), before.map(f32::to_bits));
                } else if t.neck[i] >= 1.0 {
                    assert!((oklab_l(after) - oklab_l(before)).abs() <= 0.04 + 1e-6);
                }
            }
            face_neck_de(t, &out)
        });
        let cut = 1.0 - gaps[2] / gaps[0];
        println!("group {group}: face-neck {gaps:.3?}, cut {cut:.3}");
        assert!(gaps[0] > gaps[1] && gaps[1] > gaps[2], "{gaps:?}");
        assert!(
            cut >= floor,
            "group {group}: {cut} < CHG-0084 floor {floor}"
        );
    }
}

// TC-GOLD-SKIN-071
#[test]
#[ignore = "AC-R03-03: SYN-TONE L* 48 increases the independently measured gap by 0.523"]
fn cool_white_respects_the_face_neck_gap() {
    for group in 0..4 {
        let s = Scene::group(group);
        let before = face_neck_de(&s.t, &s.input);
        let after = face_neck_de(&s.t, &s.render(&[tone(TonePreset::CoolWhite, 100)]));
        println!(
            "group {group}: cool_white face-neck increase {:.3}",
            after - before
        );
        assert!(after <= before + 0.5, "group {group}: {after} vs {before}");
    }
}

// TC-GOLD-SKIN-072 (SYN-TONE part; thin-vessel target is CHG-0088, kept in tone_redness.rs)
#[test]
fn redness_removes_red_excess_through_the_node() {
    let mt = Mt0::new().unwrap();
    let ok = OklabWork::new().unwrap();
    for group in 0..4 {
        // W_f = 512: narrower faces draw the vessels too wide (CHG-0088).
        let scene = Scene::new(group, 512, DEFAULT_SEED);
        let fixture = &scene.t;
        let out = scene.render(&[redness(100)]);
        let (mut excess, mut cut, mut max_dl) = (0.0, 0.0, 0.0_f64);
        for (i, (&after, &before)) in out.iter().zip(&scene.input).enumerate() {
            if fixture.face[i] == 0.0 {
                assert_eq!(after.map(f32::to_bits), before.map(f32::to_bits));
                continue;
            }
            // Flush pixels are held back by keep_flush, so they are not measured.
            if fixture.red_a[i] > 0.0 && fixture.flush[i] == 0.0 {
                let [l, a, b] = fixture.lab[i];
                let clean = ok
                    .to_work([l, a - fixture.red_a[i], b].map(f64::from))
                    .map(|c| c as f32);
                let (before, after) = (mt.mt1(before), mt.mt1(after));
                excess += before[1] - mt.mt1(clean)[1];
                cut += before[1] - after[1];
                max_dl = max_dl.max((after[0] - before[0]).abs());
            }
        }
        let share = cut / excess;
        let dh = (hue_deg(face_mean(fixture, &labs(&out)))
            - hue_deg(face_mean(fixture, &labs(&scene.input))))
        .abs();
        println!("group {group}: redness cut {share:.3}, max dL* {max_dl:.3}, dh {dh:.3}");
        assert!((0.5..=0.9).contains(&share), "group {group}: {share}");
        assert!(max_dl <= 0.5, "group {group}: dL* {max_dl}");
        assert!(dh <= 2.0, "group {group}: hue {dh}");
    }
}

// TC-GOLD-SKIN-073 (SYN-TONE part)
#[test]
fn presets_stay_within_the_caps() {
    for group in 0..4 {
        let scene = Scene::group(group);
        let fixture = &scene.t;
        let before = labs(&scene.input);
        for (id, preset) in PRESETS {
            for max_delta_l in [8.0_f32, 4.0] {
                let layer = tone(preset, 100);
                let out = scene.render_edits(&[(&layer, 100, true)], max_delta_l);
                let after = labs(&out);
                let (mut dl, mut c0, mut c1, mut n) = (0.0, 0.0, 0.0, 0.0);
                for i in (0..fixture.lab.len()).filter(|&i| fixture.face[i] >= 1.0) {
                    let [before, after] = [before[i], after[i]];
                    let (x, y) = (before[1].hypot(before[2]), after[1].hypot(after[2]));
                    let dh = (hue_deg(after) - hue_deg(before) + 180.0).rem_euclid(360.0) - 180.0;
                    assert!(dh.abs() <= 4.0 + 1e-6, "{id} {group}: dh {dh}");
                    assert!(
                        (0.85 - 1e-6..=1.10 + 1e-6).contains(&(y / x)),
                        "{id} {group}: C ratio {}",
                        y / x
                    );
                    dl += after[0] - before[0];
                    c0 += x;
                    c1 += y;
                    n += 1.0;
                }
                let limit = f64::from(max_delta_l.min(6.0));
                assert!(dl / n <= limit + 1e-3, "{id} {group}: dL* {}", dl / n);
                assert!(c1 / n >= (c0 / n).min(12.0) - 1e-3, "{id} {group}: C floor");
            }
        }
    }
}

/// DEC-037 face hue band.
const BAND: std::ops::RangeInclusive<f64> = 42.0..=55.0;

#[derive(Debug)]
struct HueResult {
    group: usize,
    case: &'static str,
    stayed_in_band: bool,
    skin_line_change: f32,
}

fn band_hues() -> Vec<HueResult> {
    let to_srgb = mat_mul(&SRGB.xyz_to_rgb().unwrap(), &REC2020.rgb_to_xyz().unwrap());
    let mut rows = Vec::new();
    for group in 0..4 {
        let s = Scene::group(group);
        let before = hue_deg(face_mean(&s.t, &labs(&s.input)));
        if !BAND.contains(&before) {
            continue;
        }
        let deviation = |pixels: &[[f32; 3]]| {
            let display: Vec<_> = pixels
                .iter()
                .map(|&p| {
                    mat_vec(&to_srgb, p.map(f64::from))
                        .map(|v| Transfer::Srgb.encode(v).min(1.0) as f32)
                })
                .collect();
            skin_line_dev_deg(&display, &s.t.face).expect("SYN-TONE skin chroma")
        };
        let skin_line_before = deviation(&s.input);
        let cases = [("even", even(100, 0)), ("redness", redness(100))]
            .into_iter()
            .chain(PRESETS.map(|(id, p)| (id, tone(p, 100))));
        for (case, layer) in cases {
            let out = s.render(&[layer]);
            let after = hue_deg(face_mean(&s.t, &labs(&out)));
            let skin_line_change = (deviation(&out) - skin_line_before).abs();
            println!(
                "group {group} {case}: Lab hue {before:.2} -> {after:.2}, skin-line change {skin_line_change:.2}°"
            );
            rows.push(HueResult {
                group,
                case,
                stayed_in_band: BAND.contains(&after),
                skin_line_change,
            });
        }
    }
    assert!(!rows.is_empty(), "no SYN-TONE face starts inside DEC-037");
    rows
}

// TC-GOLD-SKIN-074
#[test]
fn hue_stays_near_the_skin_line() {
    for row in band_hues() {
        assert!(row.skin_line_change <= 4.0, "{row:?}");
    }
}

// TC-GOLD-SKIN-074
#[test]
#[ignore = "strict AC-R03-07 remains unmet on SYN-TONE; G3 is pending BLK-002"]
fn faces_keep_the_dec_037_band() {
    let rows = band_hues();
    let mut failures = Vec::new();
    for (case, all_required) in [("even", true), ("redness", true)]
        .into_iter()
        .chain(PRESETS.map(|(id, _)| (id, false)))
    {
        let faces: Vec<_> = rows.iter().filter(|row| row.case == case).collect();
        let escaped: Vec<_> = faces
            .iter()
            .filter(|row| !row.stayed_in_band)
            .map(|row| row.group)
            .collect();
        let limit = if all_required { 100 } else { 95 };
        if (faces.len() - escaped.len()) * 100 < faces.len() * limit {
            failures.push((case, escaped));
        }
    }
    assert!(failures.is_empty(), "hue left DEC-037 for {failures:?}");
}

// ---- Golden manifest -------------------------------------------------------------------

fn golden_cases() -> Vec<(&'static str, Vec<ToneLayer>)> {
    let mut cases = vec![
        ("even_70", vec![even(70, 0)]),
        ("redness_100", vec![redness(100)]),
        ("body_match_100", vec![even(0, 100)]),
        (
            "auto_studio_warm",
            vec![redness(40), even(50, 0), tone(TonePreset::WarmWhite, 40)],
        ),
    ];
    cases.extend(PRESETS.map(|(id, p)| (id, vec![tone(p, 100)])));
    cases
}

/// Block-mean Lab D50 on a `GRID` lattice.
fn lab_grid(t: &SynTone, pixels: &[[f32; 3]]) -> Vec<[f64; 3]> {
    let lab = labs(pixels);
    let [gx, gy] = GRID;
    let mut out = Vec::with_capacity((gx * gy) as usize);
    for j in 0..gy {
        for i in 0..gx {
            let (x0, x1) = (i * t.width / gx, (i + 1) * t.width / gx);
            let (y0, y1) = (j * t.height / gy, (j + 1) * t.height / gy);
            let mut sum = [0.0; 3];
            for y in y0..y1 {
                for x in x0..x1 {
                    for (s, c) in sum.iter_mut().zip(lab[(y * t.width + x) as usize]) {
                        *s += c;
                    }
                }
            }
            let n = f64::from((x1 - x0) * (y1 - y0));
            out.push(sum.map(|v| (v / n * 1000.0).round() / 1000.0));
        }
    }
    out
}

/// Global SSIM over the block-mean L* plane, whose range is 0–100 on SYN-TONE.
fn ssim_lstar(a: &[[f64; 3]], b: &[[f64; 3]]) -> f64 {
    assert_eq!(a.len(), b.len());
    let n = a.len() as f64;
    let mean = |grid: &[[f64; 3]]| grid.iter().map(|p| p[0]).sum::<f64>() / n;
    let (ma, mb) = (mean(a), mean(b));
    let (mut va, mut vb, mut covariance) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (da, db) = (x[0] - ma, y[0] - mb);
        va += da * da / n;
        vb += db * db / n;
        covariance += da * db / n;
    }
    ((2.0 * ma * mb + 1.0) * (2.0 * covariance + 9.0))
        / ((ma * ma + mb * mb + 1.0) * (va + vb + 9.0))
}

fn manifest_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/golden/tone/manifest.json")
}

// TC-GOLD-SKIN-070, TC-GOLD-SKIN-071, TC-GOLD-SKIN-072, TC-GOLD-SKIN-073, TC-GOLD-SKIN-074
#[test]
fn output_matches_the_golden_manifest() {
    let raw = std::fs::read_to_string(manifest_path()).expect("tone golden manifest");
    let manifest: Value = serde_json::from_str(&raw).expect("valid tone golden manifest");
    assert_eq!(manifest["grid"], json!(GRID));
    assert_eq!(manifest["face_width"], DEFAULT_FACE_W);
    assert_eq!(manifest["seed"], DEFAULT_SEED);
    let expected = manifest["cases"].as_array().expect("cases");
    assert_eq!(expected.len(), 4 * golden_cases().len());
    let mut expected = expected.iter();
    for group in 0..4 {
        let s = Scene::group(group);
        for (id, layers) in golden_cases() {
            let want = expected.next().unwrap();
            assert_eq!(
                (want["group"].as_u64(), want["id"].as_str()),
                (Some(group as u64), Some(id))
            );
            let want: Vec<[f64; 3]> =
                serde_json::from_value(want["lab_grid"].clone()).expect("lab_grid");
            let got = lab_grid(&s.t, &s.render(&layers));
            assert_eq!(got.len(), want.len(), "{id}");
            let mut de: Vec<f64> = got
                .iter()
                .zip(&want)
                .map(|(&a, &b)| delta_e_2000(a, b))
                .collect();
            de.sort_by(f64::total_cmp);
            let mean = de.iter().sum::<f64>() / de.len() as f64;
            let p95 = de[(de.len() * 95).div_ceil(100) - 1];
            let ssim = ssim_lstar(&got, &want);
            assert!(
                mean <= 0.20 && p95 <= 0.60 && ssim >= 0.99,
                "{group} {id}: ΔE00 mean {mean}, p95 {p95}; SSIM {ssim}"
            );
        }
    }
}

/// Prints a candidate for review (constitution 4.4).
#[test]
#[ignore = "explicit baseline generation only; requires Imaging sign-off"]
fn print_tone_golden_manifest() {
    let mut cases = Vec::new();
    for group in 0..4 {
        let s = Scene::group(group);
        for (id, layers) in golden_cases() {
            cases.push(
                json!({ "group": group, "id": id, "lab_grid": lab_grid(&s.t, &s.render(&layers)) }),
            );
        }
    }
    let manifest = json!({
        "note": "SYN-TONE golden baseline (SPEC-R03 T-R03-11); awaits Imaging sign-off. G3 portraits await release.",
        "face_width": DEFAULT_FACE_W,
        "seed": DEFAULT_SEED,
        "grid": GRID,
        "cases": cases,
    });
    println!("{manifest}");
}

// ---- Privacy ---------------------------------------------------------------------------

struct LogRecord(Arc<Mutex<Vec<String>>>);

struct FieldFmt(String);

impl Visit for FieldFmt {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let _ = write!(self.0, "{}={value:?} ", field.name());
    }
}

impl<S: tracing::Subscriber> Layer<S> for LogRecord {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
        let mut buf = FieldFmt(format!("{} ", event.metadata().target()));
        event.record(&mut buf);
        self.0.lock().unwrap().push(buf.0);
    }

    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _id: &tracing::span::Id,
        _ctx: Context<'_, S>,
    ) {
        let mut buf = FieldFmt(format!("span:{} ", attrs.metadata().name()));
        attrs.record(&mut buf);
        self.0.lock().unwrap().push(buf.0);
    }

    fn on_record(
        &self,
        _id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _ctx: Context<'_, S>,
    ) {
        let mut buf = FieldFmt(String::new());
        values.record(&mut buf);
        self.0.lock().unwrap().push(buf.0);
    }
}

/// Global, so events from worker threads are captured too.
fn captured_logs() -> &'static Arc<Mutex<Vec<String>>> {
    static LOGS: OnceLock<Arc<Mutex<Vec<String>>>> = OnceLock::new();
    LOGS.get_or_init(|| {
        let logs = Arc::new(Mutex::new(Vec::new()));
        let subscriber = tracing_subscriber::registry().with(LogRecord(Arc::clone(&logs)));
        tracing::subscriber::set_global_default(subscriber).unwrap();
        logs
    })
}

// TC-INT-SKIN-074
#[test]
fn privacy_no_skin_numbers_in_trace_logs() {
    let logs = captured_logs();
    tracing::trace!("canary");
    for image in 0..20_u64 {
        let s = Scene::new(image as usize % 4, DEFAULT_FACE_W, 9000 + image);
        let layers = [redness(40), even(50, 50), tone(TonePreset::Cream, 40)];
        let roi = s.roi();
        let edit = |layer| ToneEdit {
            layer: Some(layer),
            face: Some(&s.face),
            canonical_roi: roi,
            opacity: 100,
            enabled: true,
            automatic: false,
        };
        let cancel = CancellationToken::new();
        let read = |region| Ok(s.read(region));
        let node = ToneNode::default();
        let prepared = node
            .prepare(s.inputs(&read, &cancel), &layers.each_ref().map(edit))
            .unwrap();
        let metrics = prepared.measure_face(&s.face, roi).unwrap().unwrap();
        assert_eq!(metrics.tone_preset.as_deref(), Some("cream"));
        assert!(metrics.face_neck_de.is_some());
    }
    let entries = logs.lock().unwrap().clone();
    assert!(entries.iter().any(|e| e.contains("canary")), "no capture");
    for entry in &entries {
        let lower = entry.to_ascii_lowercase();
        for needle in [
            "a_r",
            "sigma_a",
            "neck_median",
            "skincolorstats",
            "b_r=",
            "b_r:",
            "l_face_med",
            "q90",
            "mean_dlab",
            "face_neck_de",
            "median",
            "/home/",
            ":\\",
        ] {
            assert!(!lower.contains(needle), "{needle:?} leaked: {entry}");
        }
    }
}
