//! SYN-HL: unclipped HDR ground truth, clipped per channel at 1.0 before WB, then re-mosaiced
//! (golden-manifest; input of the highlight-reconstruction gate).

// Image sizes are tiny compared with f64/f32 precision.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

use literaw_testkit::mosaic_synth::{Pattern, remosaic};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 64;
const REGION_W: usize = WIDTH / REGIONS;
const REGIONS: usize = 5;

/// Camera-native colour of each region (before WB): sky, lamp, glossy skin, white shirt,
/// bright coloured object. The three channels differ so 1, 2 or 3 of them can clip.
const COLOURS: [[f64; 3]; REGIONS] = [
    [0.45, 0.80, 1.00],
    [0.80, 1.00, 0.55],
    [0.75, 1.00, 0.60],
    [0.60, 1.00, 0.75],
    [1.00, 0.55, 0.30],
];

#[derive(Debug, Clone)]
pub struct HlCase {
    /// Number of channels over 1.0 at the peak of every region (1, 2 or 3).
    pub clipped_channels: usize,
    pub width: usize,
    pub height: usize,
    pub regions: usize,
    /// Region index of each pixel.
    pub region: Vec<usize>,
    pub gt: Vec<[f32; 3]>,
    pub clipped: Vec<[f32; 3]>,
    /// RGGB mosaic of `clipped`.
    pub mosaic: Vec<f32>,
}

/// Luminance profile of a region in (0, 1], `(x, y)` in [0, 1].
fn shape(region: usize, x: f64, y: f64) -> f64 {
    let spot = |sigma: f64| (-((x - 0.5).powi(2) + (y - 0.5).powi(2)) / (sigma * sigma)).exp();
    match region {
        0 => 0.3 + 0.7 * (1.0 - y),        // sky gradient
        1 => 0.08 + 0.92 * spot(0.22),     // lamp
        2 => 0.45 + 0.55 * spot(0.15),     // skin with a specular highlight
        3 => 0.8 + 0.2 * (x * 18.0).sin(), // folds of a white shirt
        _ => 0.25 + 0.75 * spot(0.35),     // coloured object
    }
}

/// Gain that puts exactly `n` channels of `colour` above 1.0.
fn gain(colour: [f64; 3], n: usize) -> f64 {
    let mut c = colour;
    c.sort_by(|a, b| b.total_cmp(a));
    if n == 3 {
        1.3 / c[2]
    } else {
        1.0 / (c[n - 1] * c[n]).sqrt()
    }
}

/// Three variants: 1, 2 and 3 clipped channels.
#[must_use]
pub fn syn_hl(seed: u64) -> Vec<HlCase> {
    (1..=3)
        .map(|clipped_channels| {
            let mut u = crate::uniform(seed);
            let mut region = Vec::with_capacity(WIDTH * HEIGHT);
            let mut y01 = Vec::with_capacity(WIDTH * HEIGHT);
            for i in 0..WIDTH * HEIGHT {
                let (x, y) = (i % WIDTH, i / WIDTH);
                let r = x / REGION_W;
                let local = (x % REGION_W) as f64 / REGION_W as f64;
                region.push(r);
                // 0.5 % texture.
                y01.push(shape(r, local, y as f64 / HEIGHT as f64) * (0.995 + 0.005 * u()));
            }
            // Normalise so each region's brightest pixel is exactly 1.
            let mut peak = [0.0_f64; REGIONS];
            for (&r, &v) in region.iter().zip(&y01) {
                peak[r] = peak[r].max(v);
            }
            let gt: Vec<[f32; 3]> = region
                .iter()
                .zip(&y01)
                .map(|(&r, &v)| {
                    let k = gain(COLOURS[r], clipped_channels) * v / peak[r];
                    COLOURS[r].map(|c| (c * k) as f32)
                })
                .collect();
            let clipped: Vec<[f32; 3]> = gt.iter().map(|p| p.map(|v| v.min(1.0))).collect();
            let mosaic = remosaic(&clipped, WIDTH, HEIGHT, Pattern::Rggb);
            HlCase {
                clipped_channels,
                width: WIDTH,
                height: HEIGHT,
                regions: REGIONS,
                region,
                gt,
                clipped,
                mosaic,
            }
        })
        .collect()
}
