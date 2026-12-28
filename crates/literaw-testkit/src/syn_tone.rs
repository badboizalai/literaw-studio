//! SYN-TONE: synthetic skin with known chroma faults (SPEC-R03 plan §4, T-R03-02).
//!
//! Planes are Oklab. Only `+ - * /` is used, so the bytes match on every platform.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_lines
)]

/// CIELAB L* of the four Monk groups.
pub const GROUPS_L_STAR: [f32; 4] = [75.0, 62.0, 48.0, 32.0];
/// Face width used by the unit tests.
pub const DEFAULT_FACE_W: u32 = 96;
/// Seed used by the unit tests.
pub const DEFAULT_SEED: u64 = 2026;

/// Skin chroma `[a, b]` per group (Oklab hue 50°).
const BASE_AB: [[f32; 2]; 4] = [
    [0.0514, 0.0613],
    [0.0546, 0.0651],
    [0.0514, 0.0613],
    [0.0386, 0.0460],
];
/// Neck offset scale that gives face–neck ΔE00 = 7 per group.
const NECK_K: [f32; 4] = [1.278, 1.135, 1.077, 1.166];
const NECK_DIR: [f32; 3] = [-0.05, -0.004, 0.012];
const BACKGROUND: [f32; 3] = [0.62, 0.06, 0.11];

/// Red added to `a` by the rosacea patches and the vessels.
const RED_A: f32 = 0.035;
const FLUSH_A: f32 = 0.012;

/// One generated image; every plane has `width × height` entries.
#[derive(Debug, Clone, PartialEq)]
pub struct SynTone {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Face width `W_f` in pixels.
    pub face_w: f32,
    /// Face height in pixels.
    pub face_h: f32,
    /// Row of the chin.
    pub chin_y: f32,
    /// Oklab `[L, a, b]`.
    pub lab: Vec<[f32; 3]>,
    /// `face_skin` alpha.
    pub face: Vec<f32>,
    /// Neck alpha.
    pub neck: Vec<f32>,
    /// `body_skin` alpha outside the face (neck, torso, far arm).
    pub body: Vec<f32>,
    /// Cheek flush ellipses (`m_flush`).
    pub flush: Vec<f32>,
    /// `a` added by rosacea patches and vessels (ground truth).
    pub red_a: Vec<f32>,
    /// Pixels on a thin vessel.
    pub vessel: Vec<bool>,
    /// Forehead, left cheek, right cheek, nose, chin discs.
    pub regions: [Vec<bool>; 5],
}

/// splitmix64 mapped to `[0, 1)`.
fn next(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 40) as f32 / (1_u32 << 24) as f32
}

/// Compact bump: 1 at the centre, 0 at distance `r` and beyond.
fn bump(dx: f32, dy: f32, r: f32) -> f32 {
    let t = (1.0 - (dx * dx + dy * dy) / (r * r)).max(0.0);
    t * t
}

/// Squared distance from `p` to the segment `a`–`b`.
fn segment_d2(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (vx, vy) = (b[0] - a[0], b[1] - a[1]);
    let t = (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
    let (dx, dy) = (p[0] - a[0] - t * vx, p[1] - a[1] - t * vy);
    dx * dx + dy * dy
}

/// Generates group `group` (index into [`GROUPS_L_STAR`]) with face width `face_w` px.
///
/// # Panics
/// If `group >= 4`.
#[must_use]
pub fn syn_tone(group: usize, face_w: u32, seed: u64) -> SynTone {
    let wf = face_w as f32;
    let (width, height) = ((1.6 * wf) as u32, (7.1 * wf) as u32);
    let (cx, cy) = (0.8 * wf, 0.75 * wf);
    let chin_y = cy + 0.65 * wf;
    let n = (width * height) as usize;
    // Oklab L of a neutral with this L* is (L* + 16) / 116.
    let base_l = (GROUPS_L_STAR[group] + 16.0) / 116.0;
    let [base_a, base_b] = BASE_AB[group];

    // Positions below are in face widths from the face centre.
    let regions_at = [
        ([0.0, -0.38], [0.0, 0.010]),
        ([-0.24, 0.10], [0.006, 0.0]),
        ([0.24, 0.10], [0.006, 0.0]),
        ([0.0, 0.08], [0.008, 0.0]),
        ([0.0, 0.45], [-0.004, -0.006]),
    ];
    let rosacea = [([0.28, 0.27], 0.05), ([-0.10, 0.19], 0.03)];
    let vessels = [
        ([-0.38, 0.20], [-0.27, 0.27]),
        ([-0.27, 0.27], [-0.17, 0.25]),
        ([-0.27, 0.27], [-0.25, 0.36]),
    ];
    let vessel_half = (0.0015 * wf).max(0.5) / wf;

    let mut state = seed;
    // Mottling bumps: [u, v, radius = 2σ, Δa, Δb], σ in 0.01..0.03 W_f.
    let mottle: Vec<[f32; 5]> = (0..240)
        .map(|_| {
            [
                next(&mut state) - 0.5,
                next(&mut state) * 1.3 - 0.65,
                0.02 + 0.04 * next(&mut state),
                0.024 * next(&mut state) - 0.012,
                0.024 * next(&mut state) - 0.012,
            ]
        })
        .collect();

    let mut out = SynTone {
        width,
        height,
        face_w: wf,
        face_h: 1.3 * wf,
        chin_y,
        lab: Vec::with_capacity(n),
        face: Vec::with_capacity(n),
        neck: Vec::with_capacity(n),
        body: Vec::with_capacity(n),
        flush: Vec::with_capacity(n),
        red_a: Vec::with_capacity(n),
        vessel: Vec::with_capacity(n),
        regions: std::array::from_fn(|_| Vec::with_capacity(n)),
    };
    for y in 0..height {
        for x in 0..width {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (u, v) = ((px - cx) / wf, (py - cy) / wf);
            let e = (u / 0.5) * (u / 0.5) + (v / 0.65) * (v / 0.65);
            let face = ((1.0 - e) / 0.1).clamp(0.0, 1.0);
            let is_neck = py >= chin_y - 0.05 * wf && py < chin_y + 0.5 * wf && u.abs() < 0.28;
            let is_torso = py >= chin_y + 0.5 * wf && u.abs() < 0.5;
            let body = if (is_neck || is_torso) && face == 0.0 {
                1.0
            } else {
                0.0
            };
            let neck = if is_neck { body } else { 0.0 };

            let in_flush = [-0.24_f32, 0.24].iter().any(|&c| {
                let (du, dv) = ((u - c) / 0.12, (v - 0.10) / 0.09);
                du * du + dv * dv <= 1.0
            });
            let flush = if in_flush && face > 0.0 { 1.0 } else { 0.0 };
            for (plane, ([ru, rv], _)) in out.regions.iter_mut().zip(regions_at) {
                let (du, dv) = (u - ru, v - rv);
                plane.push(face > 0.0 && du * du + dv * dv <= 0.09 * 0.09);
            }

            let mut red = 0.0;
            let mut vessel = false;
            let mut pixel = BACKGROUND;
            if face > 0.0 || body > 0.0 {
                // A gentle left–right shading, so L is not a constant.
                pixel = [base_l + 0.03 * u, base_a, base_b];
                for &[mu, mv, r, da, db] in &mottle {
                    let k = bump(u - mu, v - mv, r);
                    pixel[1] += k * da;
                    pixel[2] += k * db;
                }
            }
            if face > 0.0 {
                for ([ru, rv], [da, db]) in regions_at {
                    let k = bump(u - ru, v - rv, 0.22);
                    pixel[1] += k * da;
                    pixel[2] += k * db;
                }
                pixel[1] += FLUSH_A * flush;
                for ([ru, rv], r) in rosacea {
                    red += RED_A * (4.0 * bump(u - ru, v - rv, r)).min(1.0);
                }
                vessel = vessels
                    .iter()
                    .any(|&(a, b)| segment_d2([u, v], a, b) <= vessel_half * vessel_half);
                if vessel {
                    red += RED_A;
                }
                pixel[1] += red;
            } else if body > 0.0 {
                for (c, d) in pixel.iter_mut().zip(NECK_DIR) {
                    *c += NECK_K[group] * d;
                }
            }

            out.lab.push(pixel);
            out.face.push(face);
            out.neck.push(neck);
            out.body.push(body);
            out.flush.push(flush);
            out.red_a.push(red);
            out.vessel.push(vessel);
        }
    }
    out
}

impl SynTone {
    /// FNV-1a of every plane: pins the fixture.
    #[must_use]
    pub fn fnv1a(&self) -> u64 {
        let floats = self
            .lab
            .iter()
            .flatten()
            .chain(&self.face)
            .chain(&self.neck)
            .chain(&self.body)
            .chain(&self.flush)
            .chain(&self.red_a)
            .flat_map(|v| v.to_bits().to_le_bytes());
        let flags = self
            .vessel
            .iter()
            .chain(self.regions.iter().flatten())
            .map(|&b| u8::from(b));
        floats.chain(flags).fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }
}
