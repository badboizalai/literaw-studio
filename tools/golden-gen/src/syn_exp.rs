//! SYN-EXP: 10 scenes with a known key shifted by −3…+2 EV, plus 3 intentional low/high-key
//! scenes (golden-manifest; input of the auto-tone gate).

// Image sizes are tiny compared with f64/f32 precision.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

pub const SIZE: usize = 96;
pub const OFFSETS_EV: [f64; 6] = [-3.0, -2.0, -1.0, 0.0, 1.0, 2.0];
/// Keys (EV relative to grey) of the intentional scenes: two low-key, one high-key.
const INTENTIONAL_KEYS_EV: [f64; 3] = [-2.5, -2.0, 1.5];

#[derive(Debug, Clone)]
pub struct ExpCase {
    pub scene: usize,
    /// `log2(geometric mean / 0.18)` of the image.
    pub key_ev: f64,
    /// Low/high key on purpose: auto tone must not normalise it.
    pub intentional_key: bool,
    /// Linear neutral RGB, `SIZE × SIZE`, not clipped.
    pub rgb: Vec<[f32; 3]>,
}

/// Zero-mean log2 luminance of one scene: 8×8 flat blocks whose spread grows with the scene
/// index, a vertical gradient and fine noise.
fn scene_ev(scene: usize, u: &mut impl FnMut() -> f64) -> Vec<f64> {
    let spread = 0.4 + 0.15 * (scene % 10) as f64;
    let blocks: Vec<f64> = (0..64).map(|_| crate::normal(u) * spread).collect();
    let mut ev: Vec<f64> = (0..SIZE * SIZE)
        .map(|i| {
            let (x, y) = (i % SIZE, i / SIZE);
            let gradient = y as f64 / SIZE as f64 - 0.5;
            blocks[y * 8 / SIZE * 8 + x * 8 / SIZE] + gradient + 0.05 * crate::normal(u)
        })
        .collect();
    let mean = ev.iter().sum::<f64>() / ev.len() as f64;
    for v in &mut ev {
        *v -= mean;
    }
    ev
}

fn case(scene: usize, ev: &[f64], key_ev: f64, intentional_key: bool) -> ExpCase {
    ExpCase {
        scene,
        key_ev,
        intentional_key,
        rgb: ev
            .iter()
            .map(|v| [(0.18 * (v + key_ev).exp2()) as f32; 3])
            .collect(),
    }
}

/// 60 offset cases (scenes 0–9 × [`OFFSETS_EV`]) followed by the 3 intentional ones.
#[must_use]
pub fn syn_exp(seed: u64) -> Vec<ExpCase> {
    let mut u = crate::uniform(seed);
    let mut cases = Vec::new();
    for scene in 0..10 {
        let ev = scene_ev(scene, &mut u);
        cases.extend(OFFSETS_EV.map(|o| case(scene, &ev, o, false)));
    }
    for (i, key) in INTENTIONAL_KEYS_EV.into_iter().enumerate() {
        let ev = scene_ev(i, &mut u);
        cases.push(case(10 + i, &ev, key, true));
    }
    cases
}
