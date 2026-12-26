//! SYN-SKIN: Oklab patches (skin, grey, saturated) and a synthetic portrait with its reference
//! skin mask (golden-manifest; inputs of the vibrance/saturation and `skin_protect` gates).
//! Colours are linear Rec.2020 (the working space).

// Image sizes are tiny compared with f64/f32 precision.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

use literaw_color::ColorError;
use literaw_color::oklab::{OklabWork, lab_from_lch};

pub const PORTRAIT_SIZE: usize = 128;

#[derive(Debug, Clone)]
pub struct SkinPatches {
    /// 64: L 0.45–0.9 × C 0.04–0.12 × h 40–76°.
    pub skin: Vec<[f32; 3]>,
    /// 8 neutrals.
    pub grey: Vec<[f32; 3]>,
    /// 64: 32 hues × C {0.15, 0.3}.
    pub saturated: Vec<[f32; 3]>,
}

#[derive(Debug, Clone)]
pub struct Portrait {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[f32; 3]>,
    pub skin_mask: Vec<bool>,
}

fn colour(ok: &OklabWork, l: f64, c: f64, h_deg: f64) -> [f32; 3] {
    ok.to_work(lab_from_lch([l, c, h_deg.to_radians()]))
        .map(|v| v as f32)
}

/// The patch set (no randomness).
///
/// # Errors
/// [`ColorError`] if the working-space matrices cannot be built.
pub fn skin_patches() -> Result<SkinPatches, ColorError> {
    let ok = OklabWork::new()?;
    let lerp = |a: f64, b: f64, i: u32, n: u32| a + (b - a) * f64::from(i) / f64::from(n - 1);
    let skin = (0..64)
        .map(|i| {
            colour(
                &ok,
                lerp(0.45, 0.9, i / 16, 4),
                lerp(0.04, 0.12, i / 4 % 4, 4),
                lerp(40.0, 76.0, i % 4, 4),
            )
        })
        .collect();
    let grey = (0..8)
        .map(|i| colour(&ok, lerp(0.2, 0.95, i, 8), 0.0, 0.0))
        .collect();
    let saturated = (0..64)
        .map(|i| {
            let chroma = if i < 32 { 0.15 } else { 0.3 };
            colour(&ok, 0.65, chroma, f64::from(i % 32) * 360.0 / 32.0)
        })
        .collect();
    Ok(SkinPatches {
        skin,
        grey,
        saturated,
    })
}

/// Head-and-shoulders drawing: textured skin ellipse with eyes and mouth cut out, dark hair,
/// blue clothing, grey background.
///
/// # Errors
/// [`ColorError`] if the working-space matrices cannot be built.
pub fn skin_portrait(seed: u64) -> Result<Portrait, ColorError> {
    let ok = OklabWork::new()?;
    let mut u = crate::uniform(seed);
    let n = PORTRAIT_SIZE;
    let mut rgb = Vec::with_capacity(n * n);
    let mut skin_mask = Vec::with_capacity(n * n);
    for i in 0..n * n {
        let x = (i % n) as f64 / n as f64 - 0.5;
        let y = (i / n) as f64 / n as f64 - 0.5;
        let inside = |cx: f64, cy: f64, rx: f64, ry: f64| {
            ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) < 1.0
        };
        let feature = inside(-0.11, -0.1, 0.05, 0.025)
            || inside(0.11, -0.1, 0.05, 0.025)
            || inside(0.0, 0.16, 0.09, 0.03);
        let skin = inside(0.0, 0.0, 0.27, 0.34) && !feature;
        let noise = crate::normal(&mut u);
        rgb.push(if skin {
            // Soft side light plus pore-scale texture.
            colour(&ok, 0.72 - 0.25 * x + 0.015 * noise, 0.08, 55.0)
        } else if feature {
            colour(&ok, 0.35, 0.05, 25.0)
        } else if inside(0.0, -0.08, 0.35, 0.42) {
            colour(&ok, 0.25 + 0.02 * noise, 0.02, 60.0)
        } else if y > 0.33 {
            colour(&ok, 0.45 + 0.01 * noise, 0.09, 260.0)
        } else {
            colour(&ok, 0.6 + 0.01 * noise, 0.0, 0.0)
        });
        skin_mask.push(skin);
    }
    Ok(Portrait {
        width: n,
        height: n,
        rgb,
        skin_mask,
    })
}
