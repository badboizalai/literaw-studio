use std::f64::consts::TAU;
use std::sync::Arc;

use literaw_color::oklab::OklabWork;
use literaw_core::graph::cache::{CacheEntry, CachePayload, Quality, Roi};
use literaw_core::graph::exec_cpu::{NodeExec, NodeInput};
use literaw_core::graph::registry::NodeId;
use literaw_core::nodes::presence::PresenceNode;
use literaw_core::nodes::tone::{GREY, log_lum};
use literaw_core::params::{DevelopParams, Presence};
use literaw_testkit::tone_metrics::texture_energy;
use tokio_util::sync::CancellationToken;

const WIDTH: u32 = 512;
const HEIGHT: u32 = 24;

fn render(src: &Arc<[f32]>, presence: Presence, level: u8) -> Arc<[f32]> {
    let node = PresenceNode::new(WIDTH << level);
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
                roi: Roi {
                    x: 0,
                    y: 0,
                    w: WIDTH,
                    h: HEIGHT,
                },
                level,
                quality: Quality::Settled,
                cancel: &CancellationToken::new(),
            },
        )
        .unwrap_or_else(|err| panic!("N10 CPU: {err}"));
    assert_eq!(frame.level, level);
    assert_eq!(node.id(), NodeId("N10"));
    let CachePayload::Cpu(rgb) = frame.payload else {
        panic!("expected CPU output");
    };
    assert_eq!(node.is_identity(&params), Arc::ptr_eq(src, &rgb));
    rgb
}

#[allow(clippy::cast_possible_truncation)]
fn band_noise(base: [f32; 3]) -> Arc<[f32]> {
    // Three spatial frequencies in the DoG passband, with different row phases.
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let x = f64::from(x);
            let phase = 0.37 * f64::from(y);
            let ev = 0.015
                * ((TAU * x / 5.0 + phase).sin()
                    + (TAU * x / 6.0 - phase).cos()
                    + (TAU * x / 7.0 + 2.0 * phase).sin());
            base.map(|v| v * (ev as f32).exp2())
        })
        .collect()
}

fn energy(rgb: &[f32]) -> f64 {
    let ell: Vec<_> = rgb
        .chunks_exact(3)
        .map(|p| log_lum([p[0], p[1], p[2]]))
        .collect();
    let mask: Vec<_> = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .map(|(x, y)| (12..WIDTH - 12).contains(&x) && (6..HEIGHT - 6).contains(&y))
        .collect();
    texture_energy(&ell, WIDTH as usize, HEIGHT as usize, 0.5, 2.0, &mask)
}

// TC-GOLD-TONE-004 (CPU), REQ-P05-21: neutral N10 reuses the input payload bit for bit.
#[test]
fn neutral_is_identity() {
    let src = band_noise([-0.02, GREY, 2.0]);
    let out = render(&src, Presence::default(), 0);
    assert!(Arc::ptr_eq(&src, &out));
}

// TC-GOLD-TONE-004 (CPU): −100 removes at least 80% of energy in the synthetic passband.
#[test]
fn texture_negative_reduces_band_energy() {
    let src = band_noise([GREY; 3]);
    let out = render(
        &src,
        Presence {
            texture: -100,
            ..Presence::default()
        },
        0,
    );
    let ratio = energy(&out) / energy(&src);
    println!("Texture −100 remaining band energy: {ratio:.4}");
    assert!(ratio <= 0.20);
}

// TC-GOLD-TONE-004 (CPU): positive skin protection and bit-identical negative results.
#[test]
#[allow(clippy::cast_possible_truncation)]
fn skin_protection_only_attenuates_positive_settings() {
    let work = OklabWork::new().unwrap();
    let skin = work
        .work_from_lch([0.57, 0.08, 58.0_f64.to_radians()])
        .map(|v| v as f32);
    let src = band_noise(skin);
    for (texture, clarity) in [(100_i16, 0), (0, 100)] {
        let settings = |sign: i16, skin_protect| Presence {
            texture: sign * texture,
            clarity: sign * clarity,
            skin_protect,
            ..Presence::default()
        };
        let base = energy(&src);
        let off = energy(&render(&src, settings(1, false), 0)) - base;
        let on = energy(&render(&src, settings(1, true), 0)) - base;
        let ratio = on / off;
        println!("Texture {texture:+}, clarity {clarity:+} skin energy change ratio: {ratio:.4}");
        assert!(off > 0.0 && on > 0.0 && ratio <= 0.55);
        let neg_off = render(&src, settings(-1, false), 0);
        let neg_on = render(&src, settings(-1, true), 0);
        assert!(
            neg_off
                .iter()
                .zip(neg_on.iter())
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
    }
}

// TC-GOLD-TONE-004 (CPU), REQ-P05-13: preview L2 uses σ₁ = 0.5 px and σ₂ = 2 px.
// With a 2048 px original edge, scaling alone gives σ₁ = 0.1024 px at L2.
#[test]
fn texture_preview_clamps_sigma() {
    let src = band_noise([GREY; 3]);
    let settings = Presence {
        texture: 100,
        ..Presence::default()
    };
    let preview = render(&src, settings.clone(), 2);
    let full = render(&src, settings, 0);
    assert_eq!(preview, full);
    assert!(energy(&preview) > energy(&src) * 2.0);
}

// TC-GOLD-TONE-004 (CPU): clarity is centered on midtones.
#[test]
fn clarity_favors_midtones() {
    let mid = band_noise([GREY; 3]);
    let bright = band_noise([GREY * 64.0; 3]);
    let settings = Presence {
        clarity: 100,
        ..Presence::default()
    };
    let mid_ratio = energy(&render(&mid, settings.clone(), 0)) / energy(&mid);
    let bright_ratio = energy(&render(&bright, settings, 0)) / energy(&bright);
    assert!(mid_ratio > 2.0);
    assert!((1.0..1.2).contains(&bright_ratio));
}

// TC-GOLD-TONE-004 (CPU): texture applies less gain per EV at a strong edge.
#[test]
fn texture_rolls_off_at_strong_edges() {
    let change_per_ev = |step: f32| {
        let src: Arc<[f32]> = (0..HEIGHT)
            .flat_map(|_| 0..WIDTH)
            .flat_map(|x| [GREY * if x < WIDTH / 2 { 1.0 } else { step.exp2() }; 3])
            .collect();
        let settings = Presence {
            texture: 100,
            ..Presence::default()
        };
        let out = render(&src, settings, 0);
        let at_edge = (WIDTH / 2 + WIDTH * (HEIGHT / 2)) as usize * 3;
        (out[at_edge] / src[at_edge]).log2() / step
    };
    let weak = change_per_ev(0.1);
    let strong = change_per_ev(8.0);
    assert!(weak > 0.35);
    assert!(strong > 0.0 && strong < 0.05 * weak);
}

// TC-GOLD-TONE-004 (CPU), REQ-P05-16: the default clarity base keeps edges, so a 4 EV step gets no halo.
#[cfg(not(feature = "patent-review-filters"))]
#[test]
fn clarity_keeps_strong_edges() {
    let src: Arc<[f32]> = (0..HEIGHT)
        .flat_map(|_| 0..WIDTH)
        .flat_map(|x| [GREY * if x < WIDTH / 2 { 0.25 } else { 4.0 }; 3])
        .collect();
    let settings = Presence {
        clarity: 100,
        ..Presence::default()
    };
    let out = render(&src, settings, 0);
    let worst = src
        .iter()
        .zip(out.iter())
        .map(|(a, b)| (b / a).log2().abs())
        .fold(0.0, f32::max);
    println!("Clarity +100 worst change at a 4 EV edge: {worst:.5} EV");
    assert!(worst < 0.05);
}
