//! Scene sampled on the pixel grid at a given face width.
#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::f64::consts::TAU;

pub fn sample(width: u32, height: u32, face_width: f32, mut seed: u64) -> (Vec<f32>, Vec<f32>) {
    // Equal numbers of modes per octave; each mode carries power proportional to 1/f.
    let modes: Vec<_> = (0..9)
        .flat_map(|octave| {
            let frequency = 2.0_f64.powi(octave);
            (0..3).map(move |direction| (frequency, f64::from(direction) * TAU / 3.0))
        })
        .map(|(frequency, angle)| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let phase = (seed >> 32) as f64 / 4_294_967_296.0 * TAU;
            (
                TAU * frequency * angle.cos(),
                TAU * frequency * angle.sin(),
                phase,
                0.018 / frequency.sqrt(),
            )
        })
        .collect();

    let mut luminance = Vec::with_capacity((width * height) as usize);
    let mut support = Vec::with_capacity(luminance.capacity());
    for row in 0..height {
        let y = (f64::from(row) + 0.5 - f64::from(height) / 2.0) / f64::from(face_width);
        for col in 0..width {
            let x = (f64::from(col) + 0.5 - f64::from(width) / 2.0) / f64::from(face_width);
            let texture = modes
                .iter()
                .map(|&(kx, ky, phase, amplitude)| amplitude * (kx * x + ky * y + phase).cos())
                .sum::<f64>();
            let spot = |cx: f64, cy: f64, radius: f64| {
                (-0.5 * ((x - cx).powi(2) + (y - cy).powi(2)) / radius.powi(2)).exp()
            };
            let shade = 0.62 + 0.24 * x - 0.17 * y + 0.15 * x * y;
            let blemishes = -0.08 * spot(-0.17, -0.11, 0.016) + 0.07 * spot(0.19, 0.14, 0.046);
            let ellipse = (2.0 * x).powi(2) + (1.85 * y).powi(2);
            let edge = ((1.0 - ellipse) / 0.12).clamp(0.0, 1.0);
            luminance.push((shade + texture + blemishes) as f32);
            support.push((edge * edge * (3.0 - 2.0 * edge)) as f32);
        }
    }
    (luminance, support)
}
