//! Prepare one SPEC-R02 patch from the unchanged input of the blemish layer.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use literaw_ai::parsing::smoothstep;
use literaw_color::oklab::OklabWork;

use super::{
    BlemishSpot,
    source::{FaceGrid, PATCH_RADIUS, bilinear, squared_distance},
};
use crate::{
    heal::{CancelToken, HealEngine, HealError, PoissonParams, RoiAlpha, RoiImage},
    skin::gauss::fine_gaussian,
};

/// Feathered, full-strength replacement cropped to the target disk's bounding box.
pub struct BlemishPatch {
    /// Top-left pixel of the patch in frame O at this level.
    pub origin: [u32; 2],
    /// Final linear Rec.2020 pixels, with disk alpha already applied.
    pub image: RoiImage,
    /// Coverage of the target disk, for compositing overlapping spots.
    pub alpha: RoiAlpha,
}

/// Heal using the stored source. The image and R01 skin support are aligned to
/// the supplied grid, which must cover both disks and their filter halos (or
/// end at the image edge). Use the unchanged input for every spot in the layer.
/// Returns no patch for a disabled/unresolved spot or an unusable source.
///
/// # Errors
/// Returns a HealError for invalid input, cancellation or an engine failure.
pub fn apply_spot(
    image: &RoiImage,
    grid: FaceGrid,
    support: &[f32],
    spot: &BlemishSpot,
    engine: &dyn HealEngine,
    cancel: &dyn CancelToken,
) -> Result<Option<BlemishPatch>, HealError> {
    let Some(src) = spot.src.filter(|_| spot.selected) else {
        return Ok(None);
    };
    if !grid.pixel_count().is_some_and(|n| {
        [image.w, image.h] == grid.size
            && support.len() == n
            && n.checked_mul(3) == Some(image.px.len())
    }) {
        return Err(invalid_grid());
    }
    let radius = grid.radius(spot.r).ok_or_else(invalid_grid)?;
    let target = grid.point([spot.x, spot.y]);
    let offset = replay_offset(grid, target, grid.point([src.x, src.y]));
    let source = std::array::from_fn(|i| target[i] + f64::from(offset[i]));
    let disk_radius = PATCH_RADIUS * radius;
    if !grid.contains(target, 0.0) || !grid.contains(source, disk_radius) {
        return Ok(None);
    }
    if cancel.is_cancelled() {
        return Err(HealError::Cancelled);
    }

    let sigma_p = 0.006 * grid.face_width;
    let ring_radius = 2.6 * radius;
    // The Gaussian needs its full finite support. Include two further pixels
    // for the Poisson stencil and fractional source samples.
    let halo = f64::from((3.0 * sigma_p).ceil()) + 2.0;
    let start: [u32; 2] = std::array::from_fn(|i| {
        ((target[i] - ring_radius).min(source[i] - disk_radius) - halo)
            .floor()
            .max(0.0) as u32
    });
    let end: [u32; 2] = std::array::from_fn(|i| {
        ((target[i] + ring_radius).max(source[i] + disk_radius) + halo)
            .ceil()
            .min(f64::from(grid.size[i] - 1)) as u32
            + 1
    });
    let [w, h] = std::array::from_fn(|i| end[i] - start[i]);
    let center: [f64; 2] = std::array::from_fn(|i| target[i] - f64::from(start[i]));
    let pixels = w as usize * h as usize;
    let mut roi = RoiImage {
        w,
        h,
        px: Vec::with_capacity(3 * pixels),
    };
    let mut alpha = RoiAlpha {
        w,
        h,
        a: Vec::with_capacity(pixels),
    };
    let mut skin = Vec::with_capacity(pixels);
    let mut ring = Vec::new();
    let disk_squared = disk_radius.powi(2);
    let ring_squared = disk_squared..=ring_radius.powi(2);
    for y in 0..h {
        for x in 0..w {
            let p = (start[1] + y) as usize * image.w as usize + (start[0] + x) as usize;
            roi.px.extend_from_slice(&image.px[3 * p..3 * p + 3]);
            skin.push(support[p]);
            let d2 = squared_distance([f64::from(x), f64::from(y)], center);
            if ring_squared.contains(&d2) {
                ring.push(alpha.a.len());
            }
            let a = if d2 < disk_squared {
                1.0 - smoothstep(1.2, PATCH_RADIUS as f32, (d2.sqrt() / radius) as f32)
            } else {
                0.0
            };
            if a > 0.0
                && (!(0.0..=f64::from(w - 1)).contains(&(f64::from(x) + f64::from(offset[0])))
                    || !(0.0..=f64::from(h - 1)).contains(&(f64::from(y) + f64::from(offset[1]))))
            {
                return Ok(None);
            }
            alpha.a.push(a);
        }
    }
    if alpha.a.iter().all(|&a| a == 0.0) {
        return Ok(None);
    }
    let mut healed = engine.heal(&roi, &alpha, offset, &PoissonParams::default(), cancel)?;
    if [healed.w, healed.h] != [w, h] || healed.px.len() != roi.px.len() {
        return Err(invalid_grid());
    }
    if !match_texture(&roi, &mut healed, &alpha, &skin, &ring, sigma_p, offset)? {
        return Ok(None);
    }

    let origin = std::array::from_fn(|i| grid.origin[i] + start[i]);
    Ok(Some(crop_patch(
        &roi,
        &healed,
        &alpha,
        origin,
        center,
        disk_radius,
    )))
}

fn replay_offset(grid: FaceGrid, target: [f64; 2], source: [f64; 2]) -> [f32; 2] {
    std::array::from_fn(|i| {
        let d = source[i] - target[i];
        // Keep integer search translations exact after f32 frame-O storage.
        let epsilon = f64::from(f32::EPSILON) * f64::from(grid.frame_size[i]);
        if (d - d.round()).abs() <= epsilon {
            d.round() as f32
        } else {
            d as f32
        }
    })
}

fn crop_patch(
    original: &RoiImage,
    healed: &RoiImage,
    alpha: &RoiAlpha,
    origin: [u32; 2],
    center: [f64; 2],
    disk_radius: f64,
) -> BlemishPatch {
    let (w, h) = (healed.w, healed.h);
    let x0 = (center[0] - disk_radius).ceil().max(0.0) as usize;
    let y0 = (center[1] - disk_radius).ceil().max(0.0) as usize;
    let x1 = (center[0] + disk_radius).floor().min(f64::from(w - 1)) as usize + 1;
    let y1 = (center[1] + disk_radius).floor().min(f64::from(h - 1)) as usize + 1;
    let (patch_w, patch_h) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let mut patch = BlemishPatch {
        origin: [origin[0] + x0 as u32, origin[1] + y0 as u32],
        image: RoiImage {
            w: patch_w,
            h: patch_h,
            px: Vec::new(),
        },
        alpha: RoiAlpha {
            w: patch_w,
            h: patch_h,
            a: Vec::new(),
        },
    };
    for y in y0..y1 {
        for x in x0..x1 {
            let i = y * w as usize + x;
            let a = alpha.a[i];
            let rgb = if a > 0.0 { healed } else { original };
            patch.image.px.extend_from_slice(&rgb.px[3 * i..3 * i + 3]);
            patch.alpha.a.push(a);
        }
    }
    patch
}

fn invalid_grid() -> HealError {
    HealError::InvalidArg {
        path: "blemish".into(),
        reason: "invalid_grid".into(),
        max: None,
    }
}

fn pore_band(image: &RoiImage, skin: &[f32], sigma: f32, oklab: &OklabWork) -> Vec<f32> {
    let l: Vec<_> = image
        .px
        .chunks_exact(3)
        .map(|p| to_lab(oklab, p)[0] as f32)
        .collect();
    let base = fine_gaussian(&l, skin, image.w, image.h, sigma);
    l.into_iter().zip(base).map(|(l, b0)| l - b0).collect()
}

fn to_lab(oklab: &OklabWork, rgb: &[f32]) -> [f64; 3] {
    oklab.from_work([rgb[0], rgb[1], rgb[2]].map(f64::from))
}

fn match_texture(
    original: &RoiImage,
    healed: &mut RoiImage,
    alpha: &RoiAlpha,
    skin: &[f32],
    ring: &[usize],
    sigma_p: f32,
    offset: [f32; 2],
) -> Result<bool, HealError> {
    if ring.is_empty() {
        return Ok(true);
    }
    let oklab = OklabWork::new().map_err(|_| invalid_grid())?;
    let p_in = pore_band(original, skin, sigma_p, &oklab);
    let p_healed = pore_band(healed, skin, sigma_p, &oklab);
    let disk = alpha.a.iter().enumerate().filter(|&(_, &a)| a > 0.0);
    let reference = ring
        .iter()
        .map(|&i| f64::from(p_in[i]).powi(2))
        .sum::<f64>()
        / ring.len() as f64
        * disk.clone().count() as f64;
    let acceptable = 0.7 * reference..=1.3 * reference;
    let energy = disk
        .clone()
        .map(|(i, _)| f64::from(p_healed[i]).powi(2))
        .sum::<f64>();
    if acceptable.contains(&energy) {
        return Ok(true);
    }

    let [dx, dy] = offset.map(f64::from);
    let w = healed.w as usize;
    // E(g) = Σ((1 − alpha) * P_healed + g * alpha * P_source)².
    // Fit g against the whole disk so the 0.4r feather is included in the match.
    let mut terms = [0.0; 3];
    let source: Vec<_> = disk
        .clone()
        .map(|(i, &a)| {
            let point = [(i % w) as f64 + dx, (i / w) as f64 + dy];
            let a = f64::from(a);
            let insert = a * bilinear(&p_in, [healed.w, healed.h], point);
            let keep = (1.0 - a) * f64::from(p_healed[i]);
            terms[0] += insert * insert;
            terms[1] += insert * keep;
            terms[2] += keep * keep;
            insert
        })
        .collect();
    let [a, half_b, c] = terms;
    let gain = if a > 0.0 {
        let discriminant = half_b.mul_add(half_b, a * (reference - c));
        ((discriminant.max(0.0).sqrt() - half_b) / a).max(0.0)
    } else {
        0.0
    };
    let fitted = gain.mul_add(gain.mul_add(a, 2.0 * half_b), c).max(0.0);
    if !acceptable.contains(&fitted) {
        return Ok(false);
    }
    for ((i, &alpha), insert) in disk.zip(source) {
        let delta = gain.mul_add(insert, -f64::from(alpha) * f64::from(p_healed[i]));
        if delta != 0.0 {
            let dst = &mut healed.px[3 * i..3 * i + 3];
            let mut lab = to_lab(&oklab, dst);
            lab[0] += delta;
            dst.copy_from_slice(&oklab.to_work(lab).map(|v| v as f32));
        }
    }
    Ok(true)
}
