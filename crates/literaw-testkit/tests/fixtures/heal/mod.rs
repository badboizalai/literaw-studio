//! SPEC-M06 T-M06-14 — synthetic scenes for the heal evaluation. No photos: every pixel is
//! generated here, so there is no licence or privacy question.

#![allow(
    dead_code, // each test uses a part
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use literaw_retouch::heal::{RoiAlpha, RoiImage};

pub const TEXTURES: [&str; 6] = ["brick", "grass", "sand", "water", "wall", "skin"];

/// Uniform `[0, 1)` value of a lattice point.
pub fn hash(x: i32, y: i32, salt: u32) -> f32 {
    let mut n = x
        .cast_unsigned()
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(y.cast_unsigned().wrapping_mul(0x85eb_ca77))
        .wrapping_add(salt.wrapping_mul(0xc2b2_ae3d));
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
    f32::from(((n ^ (n >> 15)) >> 16) as u16) / 65_536.0
}

/// Smooth value noise in `[-0.5, 0.5)`; `period` lattice cells repeat when it is positive.
fn value_noise(x: f32, y: f32, period: i32, salt: u32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(x - fx), ease(y - fy));
    let at = |dx: i32, dy: i32| {
        let wrap = |v: i32| if period > 0 { v.rem_euclid(period) } else { v };
        hash(wrap(ix + dx), wrap(iy + dy), salt)
    };
    let top = at(0, 0) + tx * (at(1, 0) - at(0, 0));
    let bottom = at(0, 1) + tx * (at(1, 1) - at(0, 1));
    top + ty * (bottom - top) - 0.5
}

/// Display-referred colour of one texture pixel.
pub fn texel(name: &str, x: u32, y: u32) -> [f32; 3] {
    let (ix, iy) = (x as i32, y as i32);
    let (fx, fy) = (x as f32, y as f32);
    let grain = |amount: f32| (hash(ix, iy, 1) - 0.5) * amount;
    match name {
        "brick" => {
            let row = iy / 30;
            let sx = ix + 32 * (row % 2);
            if iy % 30 < 4 || sx % 64 < 4 {
                [0.62 + grain(0.04); 3]
            } else {
                let tone = (hash(sx / 64, row, 2) - 0.5) * 0.06 + grain(0.05);
                [0.55 + tone, 0.30 + tone, 0.24 + tone]
            }
        }
        "grass" => {
            let slant = fx + 0.5 * fy;
            let blades = value_noise(slant / 6.0, fy / 24.0, 16, 3);
            let clumps = value_noise(slant / 12.0, fy / 12.0, 8, 4);
            let v = 0.30 * blades + 0.12 * clumps + grain(0.04);
            [0.28 + 0.8 * v, 0.44 + v, 0.18 + 0.5 * v]
        }
        "sand" => {
            let v = grain(0.10) + 0.05 * value_noise(fx / 3.0, fy / 3.0, 0, 5);
            [0.74 + v, 0.65 + v, 0.50 + 0.9 * v]
        }
        "water" => {
            let v = 0.06 * (fx * 0.11 + 0.9 * (fy * 0.05).sin()).sin()
                + 0.05 * (fy * 0.23 + fx * 0.04).sin()
                + grain(0.02);
            [0.22 + 0.6 * v, 0.42 + v, 0.55 + v]
        }
        // Shading of a cheek, blotches and pores.
        "skin" => {
            let v = 0.08 * value_noise(fx / 120.0, fy / 120.0, 0, 8)
                + 0.03 * value_noise(fx / 9.0, fy / 9.0, 0, 9)
                + 0.03 * value_noise(fx / 2.5, fy / 2.5, 0, 10)
                + grain(0.015);
            [0.78 + v, 0.60 + v, 0.50 + v]
        }
        _ => {
            let v = 0.05 * value_noise(fx / 90.0, fy / 90.0, 0, 6)
                + 0.04 * value_noise(fx / 7.0, fy / 7.0, 0, 7)
                + grain(0.03);
            [0.80 + v, 0.78 + v, 0.72 + v]
        }
    }
}

/// Linear RGB of a texture.
pub fn texture(name: &str, w: u32, h: u32) -> RoiImage {
    texture_at(name, [0, 0], w, h)
}

/// The window of a texture whose top-left corner is `at`.
fn texture_at(name: &str, at: [u32; 2], w: u32, h: u32) -> RoiImage {
    let px = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .flat_map(|(x, y)| texel(name, at[0] + x, at[1] + y).map(|v| v.max(0.0).powf(2.2)))
        .collect();
    RoiImage { w, h, px }
}

/// Paints `color` over every pixel `inside` accepts and returns the matching mask.
pub fn paint(img: &mut RoiImage, color: [f32; 3], inside: impl Fn(f32, f32) -> bool) -> RoiAlpha {
    let mut a = vec![0.0; (img.w * img.h) as usize];
    for (i, alpha) in a.iter_mut().enumerate() {
        let x = (i as u32 % img.w) as f32 + 0.5;
        let y = (i as u32 / img.w) as f32 + 0.5;
        if inside(x, y) {
            *alpha = 1.0;
            img.px[3 * i..3 * i + 3].copy_from_slice(&color);
        }
    }
    RoiAlpha {
        w: img.w,
        h: img.h,
        a,
    }
}

/// The mask grown by `r` px, so the edge of a painted defect is replaced too.
pub fn dilate(mask: &RoiAlpha, r: i32) -> RoiAlpha {
    let (w, h) = (mask.w as i32, mask.h as i32);
    let a = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let hit = (-r..=r)
                .flat_map(|dy| (-r..=r).map(move |dx| (x + dx, y + dy)))
                .any(|(u, v)| {
                    (0..w).contains(&u) && (0..h).contains(&v) && mask.a[(v * w + u) as usize] > 0.0
                });
            f32::from(u8::from(hit))
        })
        .collect();
    RoiAlpha { a, ..*mask }
}

/// One case of the blind human evaluation (AC-M06-16).
pub struct Case {
    /// `heal` (dust, blemish, hair) or `remove` (person, wire, trash).
    pub group: &'static str,
    pub defect: &'static str,
    pub background: &'static str,
    /// Remove cases only: the plain backgrounds the ≥ 3.5 median is judged on.
    pub simple: bool,
    pub variant: u32,
}

/// The 30 heal/clone and 30 remove cases of AC-M06-16.
pub fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    for defect in ["dust", "blemish", "hair"] {
        let backgrounds: [&str; 2] = if defect == "dust" {
            ["wall", "water"]
        } else {
            ["skin", "skin"]
        };
        for variant in 0..10 {
            out.push(Case {
                group: "heal",
                defect,
                background: backgrounds[variant as usize % 2],
                simple: true,
                variant,
            });
        }
    }
    for defect in ["person", "wire", "trash"] {
        for variant in 0..10 {
            let simple = variant < 5;
            let background = if simple {
                ["wall", "sand", "water"][variant as usize % 3]
            } else {
                ["brick", "grass"][variant as usize % 2]
            };
            out.push(Case {
                group: "remove",
                defect,
                background,
                simple,
                variant,
            });
        }
    }
    out
}

pub const CASE_SIDE: u32 = 384;

/// The image of a case with its defect, and the mask a retoucher would brush over it.
pub fn case_scene(case: &Case) -> (RoiImage, RoiAlpha) {
    // Each case gets its own window, so raters cannot compare two cases to find the repair.
    let kind = ["dust", "blemish", "hair", "person", "wire", "trash"]
        .iter()
        .position(|d| *d == case.defect)
        .unwrap_or_default() as u32;
    let at = [case.variant * 419, kind * 431];
    let mut img = texture_at(case.background, at, CASE_SIDE, CASE_SIDE);
    let j = |salt| hash(case.variant as i32, salt, 20) - 0.5;
    let (cx, cy) = (192.0 + 60.0 * j(0), 192.0 + 60.0 * j(1));
    let mask = match case.defect {
        "dust" => {
            let r = 4.0 + 3.0 * (j(2) + 0.5);
            paint(&mut img, [0.03; 3], |x, y| (x - cx).hypot(y - cy) <= r)
        }
        "blemish" => {
            let r = 6.0 + 6.0 * (j(2) + 0.5);
            paint(&mut img, [0.33, 0.07, 0.06], |x, y| {
                (x - cx).hypot(y - cy) <= r
            })
        }
        "hair" => paint(&mut img, [0.02, 0.012, 0.008], |x, y| {
            let curve = cy + 30.0 * ((x - cx) / 50.0 + 3.0 * j(2)).sin();
            (x - cx).abs() <= 80.0 && (y - curve).abs() <= 1.2
        }),
        // Head and body of a passer-by.
        "person" => paint(&mut img, [0.05, 0.06, 0.12], |x, y| {
            (x - cx).hypot(y - (cy - 45.0)) <= 14.0
                || ((x - cx) / 22.0).powi(2) + ((y - cy) / 34.0).powi(2) <= 1.0
                || ((x - cx).abs() <= 14.0 && (cy + 20.0..cy + 70.0).contains(&y))
        }),
        "wire" => paint(&mut img, [0.015; 3], |x, y| {
            let slope = 0.6 * j(2);
            (y - (cy + slope * (x - cx))).abs() <= 2.0
        }),
        _ => paint(&mut img, [0.75, 0.72, 0.65], |x, y| {
            (x - cx).abs() + 1.4 * (y - cy).abs() <= 34.0 + 10.0 * j(2)
        }),
    };
    (img, dilate(&mask, 2))
}
