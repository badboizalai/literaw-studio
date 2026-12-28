//! SPEC-P05 T-P05-17, T-P05-31 — N10 dehaze CPU & separable 2D min filter tests.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]

use std::sync::Arc;

use literaw_color::measure::{Mt0, image_stats};
use literaw_core::graph::cache::{CacheEntry, CachePayload, Quality, Roi};
use literaw_core::graph::exec_cpu::{NodeExec, NodeInput};
use literaw_core::graph::registry::NodeId;
use literaw_core::nodes::presence::{
    PRESENCE_CONSTS_V1, PresenceNode, dehaze::apply_dehaze, dehaze::prepare_dehaze,
};
use literaw_core::ops::minfilter::min_filter_plane;
use literaw_core::ops::pyramid::Plane;
use literaw_core::params::{DevelopParams, Presence};
use tokio_util::sync::CancellationToken;

fn run_node(
    node: &PresenceNode,
    src: &Arc<[f32]>,
    w: u32,
    h: u32,
    presence: Presence,
    level: u8,
) -> Arc<[f32]> {
    let entry = Arc::new(CacheEntry::new(
        CachePayload::Cpu(Arc::clone(src)),
        size_of_val(src.as_ref()) as u64,
        NodeId("N09"),
        level,
        String::new(),
    ));
    let params = DevelopParams {
        presence,
        ..DevelopParams::default()
    };
    let frame = node
        .run_cpu(
            &params,
            NodeInput {
                inputs: &[entry],
                roi: Roi { x: 0, y: 0, w, h },
                level,
                quality: Quality::Settled,
                cancel: &CancellationToken::new(),
            },
        )
        .unwrap_or_else(|err| panic!("N10 CPU dehaze: {err}"));
    assert_eq!(frame.level, level);
    assert_eq!(node.id(), NodeId("N10"));
    let CachePayload::Cpu(rgb) = frame.payload else {
        panic!("expected CPU output");
    };
    rgb
}

/// Build a synthetic haze scene `H = J * t + A * (1 - t)` with a known `t` per scene.
/// Top band is dense haze (`t = 0.01`) so `S` and `A` are observable.
#[allow(clippy::cast_precision_loss)]
fn synthetic_haze_scene(
    w: usize,
    h: usize,
    scene_t: f32,
) -> (Vec<f32>, Vec<f32>, Vec<bool>, [f32; 3]) {
    let atmos = [0.85_f32, 0.85_f32, 0.85_f32];
    // Bright colours with one near-black channel, so the dark-channel prior holds in every patch.
    let palette: [[f32; 3]; 6] = [
        [0.65, 0.005, 0.20],
        [0.20, 0.60, 0.005],
        [0.005, 0.30, 0.65],
        [0.65, 0.45, 0.005],
        [0.005, 0.55, 0.55],
        [0.55, 0.005, 0.50],
    ];
    let mut clean = vec![0.0_f32; w * h * 3];
    let mut hazy = vec![0.0_f32; w * h * 3];
    let mut eval_mask = vec![false; w * h];
    let sky_rows = h / 8;

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let (j, t) = if y < sky_rows {
                ([0.20_f32, 0.20, 0.20], 0.01_f32)
            } else {
                let bx = x / 32;
                let by = (y - sky_rows) / 32;
                let base = palette[(bx + by * 3) % palette.len()];
                (base, scene_t)
            };
            let off = idx * 3;
            for c in 0..3 {
                clean[off + c] = j[c];
                hazy[off + c] = j[c] * t + atmos[c] * (1.0 - t);
            }
            // Skip the filter support (ρ + 2r = 13 px at 256 px) around the artificial sky step.
            eval_mask[idx] = y >= sky_rows + 13;
        }
    }
    (clean, hazy, eval_mask, atmos)
}

// TC-GOLD-TONE-004 (CPU), REQ-P05-16, CHG-0075 (option A): synthetic J·t + A(1−t) ⇒ dehaze +100
// (ω = 0.95) recovers J with MT-1 ΔE00 mean ≤ 3.5 across fixed-t scenes (t = 0.3 … 0.9) and at
// least 70% haze-error reduction at every single t.
#[cfg(feature = "patent-review-filters")]
#[test]
fn tc_gold_tone_004_dehaze_recovers_synthetic_haze() {
    let (w, h) = (256usize, 192usize);
    let mt = Mt0::new().expect("Mt0");
    let lab = |v: &[f32]| {
        v.chunks_exact(3)
            .map(|p| mt.mt1([p[0], p[1], p[2]]))
            .collect::<Vec<_>>()
    };
    let scenes = [0.3_f32, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9];
    let (mut hazy_sum, mut out_sum) = (0.0, 0.0);
    for t in scenes {
        let (clean, hazy, mask, _) = synthetic_haze_scene(w, h, t);
        let src: Arc<[f32]> = Arc::from(hazy);
        let node = PresenceNode::new(w as u32);
        let presence = Presence {
            dehaze: 100,
            ..Presence::default()
        };
        let out = run_node(&node, &src, w as u32, h as u32, presence, 0);
        let lab_clean = lab(&clean);
        let hazy_mean = image_stats(&lab_clean, &lab(&src), Some(&mask)).mean;
        let out_mean = image_stats(&lab_clean, &lab(&out), Some(&mask)).mean;
        let reduction = (hazy_mean - out_mean) / hazy_mean;
        println!(
            "dehaze +100, t={t}: ΔE00 mean hazy={hazy_mean:.3} recovered={out_mean:.3} reduction={:.1}%",
            reduction * 100.0
        );
        assert!(
            reduction >= 0.70,
            "at t={t}: expected >= 70% haze reduction (CHG-0075 A), got {:.1}% (hazy={hazy_mean:.3}, recovered={out_mean:.3})",
            reduction * 100.0
        );
        hazy_sum += hazy_mean;
        out_sum += out_mean;
    }
    let (hazy_mean, out_mean) = (hazy_sum / 7.0, out_sum / 7.0);
    println!("all scenes: hazy={hazy_mean:.3} recovered={out_mean:.3}");
    assert!(
        out_mean <= 3.5,
        "expected ΔE00 mean ≤ 3.5 across fixed-t scenes (CHG-0075 A), got {out_mean:.3}"
    );
}

// TC-GOLD-TONE-004 (CPU), REQ-P05-21: d = 0 is exact identity.
#[test]
fn tc_gold_tone_004_dehaze_zero_is_identity() {
    let (w, h) = (64usize, 48usize);
    let (_, hazy, _, _) = synthetic_haze_scene(w, h, 0.6);
    let src: Arc<[f32]> = Arc::from(hazy);
    let node = PresenceNode::new(w as u32);
    let out = run_node(&node, &src, w as u32, h as u32, Presence::default(), 0);
    assert!(Arc::ptr_eq(&src, &out));

    let prepared = prepare_dehaze(&src, w, h, w as f64, 0, &PRESENCE_CONSTS_V1);
    let direct = apply_dehaze(&src, w, h, 0.0, &prepared, &PRESENCE_CONSTS_V1);
    assert!(
        src.iter()
            .zip(&direct)
            .all(|(a, b)| a.to_bits() == b.to_bits())
    );
}

// TC-GOLD-TONE-004 (CPU), REQ-P05-16: d < 0 adds uniform atmospheric veil monotonically.
#[test]
fn tc_gold_tone_004_dehaze_negative_adds_haze_monotonically() {
    let (w, h) = (64usize, 48usize);
    let (_, hazy, _, _) = synthetic_haze_scene(w, h, 0.6);
    let src: Arc<[f32]> = Arc::from(hazy);
    let node = PresenceNode::new(w as u32);
    let prepared = prepare_dehaze(&src, w, h, w as f64, 0, &PRESENCE_CONSTS_V1);
    let veil_color = prepared.stats.atmos.map(|a| a * prepared.stats.norm_s);

    let levels = [0_i16, -25, -50, -75, -100];
    let outputs: Vec<Arc<[f32]>> = levels
        .iter()
        .map(|&dehaze| {
            run_node(
                &node,
                &src,
                w as u32,
                h as u32,
                Presence {
                    dehaze,
                    ..Presence::default()
                },
                0,
            )
        })
        .collect();

    for px in 0..(w * h) {
        let off = px * 3;
        let dist = |buf: &[f32]| -> f64 {
            (0..3)
                .map(|c| {
                    let diff = f64::from(buf[off + c]) - f64::from(veil_color[c]);
                    diff * diff
                })
                .sum::<f64>()
                .sqrt()
        };
        let d0 = dist(&outputs[0]);
        for pair in outputs.windows(2) {
            let da = dist(&pair[0]);
            let db = dist(&pair[1]);
            assert!(
                db <= da + 1e-6,
                "negative dehaze must move monotonically toward veil color: {db} > {da}"
            );
        }
        if d0 > 1e-3 {
            let d100 = dist(&outputs[4]);
            assert!(
                (d100 / d0 - 0.5).abs() < 1e-4,
                "dehaze -100 must be 50% veil: ratio={}",
                d100 / d0
            );
        }
    }
}

// TC-INT-PIPE-019 (CPU), REQ-P05-20: dehaze output is never negative and has 0 NaN/Inf on stress input.
#[test]
fn tc_int_pipe_019_dehaze_non_negative_and_stress_safe() {
    let (w, h) = (32usize, 32usize);
    let stress_vals = [
        -1.0_f32,
        -0.01,
        0.0,
        1e-10,
        0.1845,
        1.0,
        65536.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    let src: Arc<[f32]> = (0..(w * h * 3))
        .map(|i| stress_vals[i % stress_vals.len()])
        .collect();
    let node = PresenceNode::new(w as u32);
    for dehaze in [-100_i16, -30, 50, 100] {
        let out = run_node(
            &node,
            &src,
            w as u32,
            h as u32,
            Presence {
                dehaze,
                ..Presence::default()
            },
            0,
        );
        for (i, &v) in out.iter().enumerate() {
            assert!(
                v.is_finite() && v >= 0.0,
                "dehaze={dehaze} produced invalid value {v} at index {i}"
            );
        }
    }
}

// TC-GOLD-TONE-004 (CPU), plan §5.1 & §11: cache t̂ is independent of slider d.
#[test]
fn tc_gold_tone_004_dehaze_cache_reuses_t_hat_across_d() {
    let (w, h) = (64usize, 48usize);
    let (_, hazy, _, _) = synthetic_haze_scene(w, h, 0.6);
    let src: Arc<[f32]> = Arc::from(hazy);
    let node = PresenceNode::new(w as u32);

    assert_eq!(node.dehaze_cache().stats().misses, 0);
    assert_eq!(node.dehaze_cache().stats().hits, 0);

    let _ = run_node(
        &node,
        &src,
        w as u32,
        h as u32,
        Presence {
            dehaze: 50,
            ..Presence::default()
        },
        0,
    );
    let s1 = node.dehaze_cache().stats();
    assert_eq!((s1.hits, s1.misses, s1.entries), (0, 1, 1));

    for dehaze in [100_i16, 25, -40, 80] {
        let _ = run_node(
            &node,
            &src,
            w as u32,
            h as u32,
            Presence {
                dehaze,
                ..Presence::default()
            },
            0,
        );
    }
    let s2 = node.dehaze_cache().stats();
    assert_eq!((s2.hits, s2.misses, s2.entries), (4, 1, 1));

    // A different input image causes a new cache miss.
    let mut other_vec = src.to_vec();
    other_vec[0] += 0.05;
    let other: Arc<[f32]> = Arc::from(other_vec);
    let _ = run_node(
        &node,
        &other,
        w as u32,
        h as u32,
        Presence {
            dehaze: 50,
            ..Presence::default()
        },
        0,
    );
    let s3 = node.dehaze_cache().stats();
    assert_eq!((s3.hits, s3.misses, s3.entries), (4, 2, 2));
}

// TC-GOLD-TONE-004 (CPU): separable 2D min filter matches exact naive 2D minimum.
#[test]
#[allow(clippy::cast_precision_loss)]
fn tc_gold_tone_004_minfilter_matches_naive_2d() {
    let empty = Plane::new(0, 0, 0.0);
    assert!(min_filter_plane(&empty, 3).data.is_empty());

    let one = Plane::new(1, 1, 0.42);
    assert_eq!(min_filter_plane(&one, 5).at(0, 0), 0.42);

    let (w, h) = (37usize, 29usize);
    let src = Plane::from_fn(w, h, |x, y| {
        let xf = x as f32 * 0.37;
        let yf = y as f32 * 0.53;
        (xf.sin() * yf.cos()) + 0.1 * ((x * 7 + y * 13) % 11) as f32
    });

    for radius in [0usize, 1, 2, 5, 17] {
        let got = min_filter_plane(&src, radius);
        assert_eq!((got.w, got.h), (w, h));
        for y in 0..h {
            let y0 = y.saturating_sub(radius);
            let y1 = (y + radius).min(h - 1);
            for x in 0..w {
                let x0 = x.saturating_sub(radius);
                let x1 = (x + radius).min(w - 1);
                let mut best = f32::INFINITY;
                for yy in y0..=y1 {
                    for xx in x0..=x1 {
                        best = best.min(src.at(xx, yy));
                    }
                }
                assert_eq!(
                    got.at(x, y).to_bits(),
                    best.to_bits(),
                    "mismatch at ({x}, {y}) for radius {radius}"
                );
            }
        }
    }
}

// TC-GOLD-TONE-004 (CPU): combined dehaze + clarity + texture runs cleanly and deterministically.
#[test]
fn tc_gold_tone_004_presence_combined_dehaze_clarity_texture() {
    let (w, h) = (64usize, 48usize);
    let (_, hazy, _, _) = synthetic_haze_scene(w, h, 0.6);
    let src: Arc<[f32]> = Arc::from(hazy);
    let node = PresenceNode::new(w as u32);
    let settings = Presence {
        dehaze: 60,
        clarity: 40,
        texture: 30,
        skin_protect: true,
    };
    let a = run_node(&node, &src, w as u32, h as u32, settings.clone(), 0);
    let b = run_node(&node, &src, w as u32, h as u32, settings, 0);
    assert!(a.iter().all(|v| v.is_finite() && *v >= 0.0));
    assert!(
        a.iter()
            .zip(b.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits())
    );
}

/// Scene at L3 of a 24 MP frame: `H = J·t + A·(1 − t)` with `t = t_at(x, y)` below a pure-haze sky.
/// One pixel in nine is a shadow gap, so every veil cell holds the darks the percentile relies on.
/// Returns `(J, H, t)`.
#[cfg(not(feature = "patent-review-filters"))]
fn veil_scene(
    atmos: [f32; 3],
    t_at: impl Fn(usize, usize) -> f32,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let palette = [
        [0.65_f32, 0.005, 0.20],
        [0.20, 0.60, 0.005],
        [0.005, 0.30, 0.65],
        [0.65, 0.45, 0.005],
        [0.005, 0.55, 0.55],
        [0.55, 0.005, 0.50],
    ];
    let (mut clean, mut hazy, mut ts) = (Vec::new(), Vec::new(), Vec::new());
    for y in 0..VEIL_H {
        for x in 0..VEIL_W {
            let (j, t) = if y < VEIL_SKY {
                ([0.2; 3], 0.0)
            } else if x % 3 == 0 && y % 3 == 0 {
                ([0.02; 3], t_at(x, y))
            } else {
                let block = x / 32 + (y - VEIL_SKY) / 32 * 3;
                (palette[block % palette.len()], t_at(x, y))
            };
            for c in 0..3 {
                clean.push(j[c]);
                hazy.push(j[c] * t + atmos[c] * (1.0 - t));
            }
            ts.push(t);
        }
    }
    (clean, hazy, ts)
}

#[cfg(not(feature = "patent-review-filters"))]
const VEIL_W: usize = 750;
#[cfg(not(feature = "patent-review-filters"))]
const VEIL_H: usize = 500;
#[cfg(not(feature = "patent-review-filters"))]
const VEIL_SKY: usize = VEIL_H / 8;

/// MT-1 ΔE00 mean against `J` over `mask`: `[haze, dehaze +100]`.
#[cfg(not(feature = "patent-review-filters"))]
fn haze_error(clean: &[f32], hazy: Vec<f32>, mask: &[bool]) -> [f64; 2] {
    let src: Arc<[f32]> = Arc::from(hazy);
    let presence = Presence {
        dehaze: 100,
        ..Presence::default()
    };
    let (w, h) = (VEIL_W as u32, VEIL_H as u32);
    let out = run_node(&PresenceNode::new(6000), &src, w, h, presence, 3);
    let Ok(mt) = Mt0::new() else { panic!("MT-0") };
    let lab = |v: &[f32]| {
        v.chunks_exact(3)
            .map(|p| mt.mt1([p[0], p[1], p[2]]))
            .collect::<Vec<_>>()
    };
    let lab_clean = lab(clean);
    [&src, &out].map(|v| image_stats(&lab_clean, &lab(v), Some(mask)).mean)
}

// TC-GOLD-TONE-004 (CPU), REQ-P05-16, CHG-0076: the luminance-percentile veil recovers J where
// t ≥ 0.3 under neutral haze. Tinted haze loses the part of A above S (`A_c ≤ 1`), so it only has
// to meet the 70% reduction of CHG-0075.
#[cfg(not(feature = "patent-review-filters"))]
#[test]
fn tc_gold_tone_004_veil_recovers_synthetic_haze() {
    let near = |y: usize| (y - VEIL_SKY) as f32 / (VEIL_H - 1 - VEIL_SKY) as f32;
    for (atmos, limit) in [([0.85_f32; 3], 3.0), ([0.80, 0.85, 0.90], f64::INFINITY)] {
        let (clean, hazy, ts) = veil_scene(atmos, |_, y| 0.1 + 0.9 * near(y));
        let mask: Vec<_> = ts.iter().map(|&t| t >= 0.3).collect();
        let [before, after] = haze_error(&clean, hazy, &mask);
        println!(
            "dehaze +100, A={atmos:?}, t ≥ 0.3: ΔE00 mean hazy={before:.3} recovered={after:.3}"
        );
        assert!(after <= limit, "ΔE00 mean {after:.3} > {limit}");
        assert!(after <= 0.3 * before, "less than 70% haze reduction");
    }
}

// TC-GOLD-TONE-004 (CPU), CHG-0076: haze next to a dark, near object is still removed, whatever the
// position of the edge in a veil cell (6 px here).
#[cfg(not(feature = "patent-review-filters"))]
#[test]
fn tc_gold_tone_004_veil_keeps_depth_edges() {
    let edges = [372, 374, 376];
    let mut mean = 0.0;
    for edge in edges {
        let (mut clean, mut hazy, _) =
            veil_scene([0.85; 3], |x, _| if x < edge { 0.3 } else { 0.9 });
        for i in (VEIL_SKY * VEIL_W..VEIL_H * VEIL_W).filter(|i| i % VEIL_W >= edge) {
            for c in i * 3..i * 3 + 3 {
                clean[c] *= 0.25;
                hazy[c] = clean[c] * 0.9 + 0.85 * (1.0 - 0.9);
            }
        }
        // The two cells on the hazy side.
        let mask: Vec<_> = (0..VEIL_W * VEIL_H)
            .map(|i| i >= VEIL_SKY * VEIL_W && (edge - 12..edge).contains(&(i % VEIL_W)))
            .collect();
        let [before, after] = haze_error(&clean, hazy, &mask);
        println!(
            "hazy side of an edge at x={edge}: ΔE00 mean hazy={before:.3} recovered={after:.3}"
        );
        mean += after / edges.len() as f64;
    }
    assert!(mean <= 12.0, "ΔE00 mean {mean:.3} next to depth edges");
}

// TC-GOLD-TONE-004 (CPU), plan §11: frames with the same samples but another shape do not share a veil.
#[test]
fn tc_gold_tone_004_dehaze_cache_separates_frame_shapes() {
    let src: Arc<[f32]> = Arc::from(synthetic_haze_scene(64, 32, 0.6).1);
    let node = PresenceNode::new(64);
    let presence = Presence {
        dehaze: 50,
        ..Presence::default()
    };
    let _ = run_node(&node, &src, 64, 32, presence.clone(), 0);
    let _ = run_node(&node, &src, 32, 64, presence, 0);
    assert_eq!(node.dehaze_cache().stats().misses, 2);
}
