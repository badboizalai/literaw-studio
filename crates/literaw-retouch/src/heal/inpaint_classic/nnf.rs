//! Nearest-neighbour field: propagation and random search in fixed Jacobi blocks.

use literaw_color::oklab::oklab_from_linear_srgb;
use rayon::prelude::*;

use super::{
    CancelToken, ClassicInpaintParams, HealError, PATCH, R, check_cancel, filled,
    pyramid::{Level, Target},
};

/// Fixed-point steps per Oklab unit. Integer sums vectorize and never depend on order.
const SCALE: f64 = 2_048.0;
/// Clamp near Oklab 1.9 (linear 6.9): one patch row of 7 × 5 squares then fits in `i32`.
const LIMIT: f64 = 3_900.0;
/// √0.5 for the 0.5 gradient weight, halved for the central difference.
const GRADIENT_SCALE: f64 = std::f64::consts::FRAC_1_SQRT_2 / 2.0;
/// Marks box pixels whose patch does not touch the hole.
const NONE: u32 = u32::MAX;
/// Blocks between two cancellation checks.
const BLOCKS_PER_CHECK: usize = 128;
/// Upper bound on the list of source centres used for random starts.
const MAX_STARTS: usize = 1 << 16;
/// Iteration number of the random start, away from the EM iterations.
const START_ITER: u32 = u32::MAX;

/// `blake3(op.id ‖ level ‖ iter)`.
pub(super) fn seed(op_id: &str, level: u32, iter: u32) -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash.update(op_id.as_bytes());
    hash.update(&level.to_le_bytes());
    hash.update(&iter.to_le_bytes());
    *hash.finalize().as_bytes()
}

/// Per-pixel matching features of a level, with the current estimate inside the hole.
pub(super) struct Features {
    w: usize,
    h: usize,
    lab: Vec<[i16; 3]>,
    gradient: Vec<[i16; 2]>,
}

impl Features {
    pub fn new(level: &Level<'_>) -> Result<Self, HealError> {
        let mut out = Self {
            w: level.w,
            h: level.h,
            lab: filled(level.w * level.h, [0; 3])?,
            gradient: filled(level.w * level.h, [0; 2])?,
        };
        out.lab
            .par_iter_mut()
            .zip(level.px.par_chunks_exact(3))
            .for_each(|(lab, px)| *lab = quantize([px[0], px[1], px[2]]));
        let (lab, w, h) = (&out.lab, out.w, out.h);
        out.gradient
            .par_iter_mut()
            .enumerate()
            .for_each(|(p, g)| *g = gradient(lab, w, h, p));
        Ok(out)
    }

    /// Refresh the box around the hole from the estimate.
    pub fn update(&mut self, level: &Level<'_>, target: &Target) {
        let lab: Vec<_> = target.colour.par_iter().map(|&c| quantize(c)).collect();
        for (i, lab) in lab.into_iter().enumerate() {
            self.lab[target.pixel(i, level.w)] = lab;
        }
        let gradients: Vec<_> = (0..target.colour.len())
            .into_par_iter()
            .map(|i| gradient(&self.lab, self.w, self.h, target.pixel(i, level.w)))
            .collect();
        for (i, g) in gradients.into_iter().enumerate() {
            self.gradient[target.pixel(i, level.w)] = g;
        }
    }

    /// Patch SSD of Oklab plus half the L gradient; stops once it reaches `limit`.
    fn distance(&self, a: usize, b: usize, limit: u64) -> u64 {
        let corner = R * self.w + R;
        let (a, b) = (a - corner, b - corner);
        let mut sum = 0;
        for row in 0..PATCH {
            let (a, b) = (a + row * self.w, b + row * self.w);
            let lab = squares(
                self.lab[a..a + PATCH].as_flattened(),
                self.lab[b..b + PATCH].as_flattened(),
            );
            let gradient = squares(
                self.gradient[a..a + PATCH].as_flattened(),
                self.gradient[b..b + PATCH].as_flattened(),
            );
            sum += u64::from((lab + gradient).unsigned_abs());
            if sum >= limit {
                break;
            }
        }
        sum
    }
}

fn quantize(rgb: [f32; 3]) -> [i16; 3] {
    oklab_from_linear_srgb(rgb.map(f64::from))
        .map(|v| (v * SCALE).round().clamp(-LIMIT, LIMIT) as i16)
}

fn gradient(lab: &[[i16; 3]], w: usize, h: usize, p: usize) -> [i16; 2] {
    let (x, y) = (p % w, p / w);
    let l = |x: usize, y: usize| f64::from(lab[y * w + x][0]);
    [
        l((x + 1).min(w - 1), y) - l(x.saturating_sub(1), y),
        l(x, (y + 1).min(h - 1)) - l(x, y.saturating_sub(1)),
    ]
    .map(|d| (d * GRADIENT_SCALE).round() as i16)
}

fn squares(a: &[i16], b: &[i16]) -> i32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| {
            let d = i32::from(a - b);
            d * d
        })
        .sum()
}

#[derive(Clone, Copy)]
pub(super) struct Match {
    /// Level index of the source patch centre, or `NONE`.
    source: u32,
    pub distance: u64,
}

impl Match {
    pub fn source(self) -> Option<usize> {
        (self.source != NONE).then_some(self.source as usize)
    }
}

/// One match per box pixel of the [`Target`].
pub(super) struct Field {
    pub matches: Vec<Match>,
}

impl Field {
    pub fn random(level: &Level<'_>, target: &Target, op_id: &str) -> Result<Self, HealError> {
        Self::start(level, target, op_id, |_| None)
    }

    /// Double the coarse matches; a match that is no source here starts at random.
    pub fn upsample(
        level: &Level<'_>,
        target: &Target,
        coarse: &Self,
        coarse_target: &Target,
        coarse_size: [usize; 2],
        op_id: &str,
    ) -> Result<Self, HealError> {
        Self::start(level, target, op_id, |i| {
            let p = target.pixel(i, level.w);
            let own = [p % level.w, p / level.w];
            let parent: [usize; 2] =
                std::array::from_fn(|k| (own[k] / 2).clamp(R, coarse_size[k] - 1 - R));
            let x = parent[0].checked_sub(coarse_target.x0)?;
            let y = parent[1].checked_sub(coarse_target.y0)?;
            if x >= coarse_target.w || y >= coarse_target.h {
                return None;
            }
            let source = coarse.matches[y * coarse_target.w + x].source()?;
            let source = [source % coarse_size[0], source / coarse_size[0]];
            let x = (2 * source[0] + own[0]).checked_sub(2 * parent[0])?;
            let y = (2 * source[1] + own[1]).checked_sub(2 * parent[1])?;
            (x < level.w && y < level.h).then(|| y * level.w + x)
        })
    }

    fn start(
        level: &Level<'_>,
        target: &Target,
        op_id: &str,
        guess: impl Fn(usize) -> Option<usize> + Sync,
    ) -> Result<Self, HealError> {
        let sources = || (0..level.w * level.h).filter(|&p| level.is_source(p));
        let starts: Vec<u32> = sources()
            .step_by(sources().count() / MAX_STARTS + 1)
            .map(|p| p as u32)
            .collect();
        let key = seed(op_id, level.w as u32, START_ITER);
        let mut matches = filled(
            target.colour.len(),
            Match {
                source: NONE,
                distance: 0,
            },
        )?;
        matches.par_iter_mut().enumerate().for_each(|(i, m)| {
            if touches_hole(level, target, i) {
                m.source = guess(i).filter(|&p| level.is_source(p)).map_or_else(
                    || starts[scale(chacha_block::<4>(&key, i as u32)[0], starts.len())],
                    |p| p as u32,
                );
            }
        });
        Ok(Self { matches })
    }

    /// `pm_iters` passes with alternating scan order. A block reads its neighbours from
    /// the previous pass, so blocks are independent.
    pub fn search(
        &mut self,
        level: &Level<'_>,
        target: &Target,
        features: &Features,
        key: &[u8; 32],
        params: &ClassicInpaintParams,
        cancel: &dyn CancelToken,
    ) -> Result<(), HealError> {
        self.matches.par_iter_mut().enumerate().for_each(|(i, m)| {
            if let Some(source) = m.source() {
                m.distance = features.distance(target.pixel(i, level.w), source, u64::MAX);
            }
        });
        let side = params.block as usize;
        let blocks: Vec<Block> = (0..target.h)
            .step_by(side)
            .flat_map(|y0| (0..target.w).step_by(side).map(move |x0| (x0, y0)))
            .map(|(x0, y0)| Block {
                x0,
                y0,
                w: side.min(target.w - x0),
                h: side.min(target.h - y0),
            })
            .collect();
        for pass in 0..params.pm_iters {
            let scan = Scan {
                level,
                target,
                features,
                previous: &self.matches.clone(),
                key,
                pass,
            };
            for blocks in blocks.chunks(BLOCKS_PER_CHECK) {
                check_cancel(cancel)?;
                let done: Vec<Vec<Match>> = blocks.par_iter().map(|b| scan.block(b)).collect();
                for (b, done) in blocks.iter().zip(done) {
                    for (y, row) in done.chunks_exact(b.w).enumerate() {
                        self.matches[(b.y0 + y) * target.w + b.x0..][..b.w].copy_from_slice(row);
                    }
                }
            }
        }
        Ok(())
    }

    /// Share of matches whose source serves more than `limit` patches.
    pub fn reused_over(&self, limit: usize) -> f64 {
        let mut sources: Vec<usize> = self.matches.iter().filter_map(|m| m.source()).collect();
        sources.par_sort_unstable();
        let reused: usize = sources
            .chunk_by(|a, b| a == b)
            .map(<[usize]>::len)
            .filter(|&n| n > limit)
            .sum();
        reused as f64 / sources.len().max(1) as f64
    }
}

/// Whether the patch centred on box pixel `i` lies in the image and overlaps the hole.
fn touches_hole(level: &Level<'_>, target: &Target, i: usize) -> bool {
    let (x, y) = (i % target.w, i / target.w);
    let inside = |p: usize, size: usize| (R..size.saturating_sub(R)).contains(&p);
    inside(target.x0 + x, level.w)
        && inside(target.y0 + y, level.h)
        && (y.saturating_sub(R)..(y + R + 1).min(target.h)).any(|row| {
            target.distance[row * target.w..][x.saturating_sub(R)..(x + R + 1).min(target.w)]
                .iter()
                .any(|&d| d > 0)
        })
}

struct Block {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
}

/// One pass over the field, shared read-only by all blocks.
struct Scan<'a> {
    level: &'a Level<'a>,
    target: &'a Target,
    features: &'a Features,
    previous: &'a [Match],
    key: &'a [u8; 32],
    pass: u32,
}

impl Scan<'_> {
    fn block(&self, b: &Block) -> Vec<Match> {
        let (level_w, box_w) = (self.level.w, self.target.w);
        let mut own: Vec<Match> = (b.y0..b.y0 + b.h)
            .flat_map(|y| &self.previous[y * box_w + b.x0..][..b.w])
            .copied()
            .collect();
        let reverse = self.pass % 2 == 1;
        for k in 0..own.len() {
            let j = if reverse { own.len() - 1 - k } else { k };
            let mut best = own[j];
            if best.source().is_none() {
                continue;
            }
            let (x, y) = (b.x0 + j % b.w, b.y0 + j / b.w);
            let i = y * box_w + x;
            let p = self.target.pixel(i, level_w);

            // The horizontal and vertical neighbours this pass has already visited.
            for vertical in [false, true] {
                let step = |v: usize| {
                    if reverse {
                        Some(v + 1)
                    } else {
                        v.checked_sub(1)
                    }
                };
                let near = if vertical {
                    step(y).map(|y| (x, y))
                } else {
                    step(x).map(|x| (x, y))
                };
                let Some((nx, ny)) = near.filter(|&(x, y)| x < box_w && y < self.target.h) else {
                    continue;
                };
                let in_block = (b.x0..b.x0 + b.w).contains(&nx) && (b.y0..b.y0 + b.h).contains(&ny);
                let neighbour = if in_block {
                    own[(ny - b.y0) * b.w + nx - b.x0]
                } else {
                    self.previous[ny * box_w + nx]
                };
                if let Some(source) = neighbour.source() {
                    // A source lies at least R inside the image, so this stays in range.
                    let shift = if vertical { level_w } else { 1 };
                    let source = if reverse {
                        source - shift
                    } else {
                        source + shift
                    };
                    self.improve(&mut best, p, source);
                }
            }

            let counter = self.pass.wrapping_mul(self.previous.len() as u32);
            let mut radius = level_w.max(self.level.h);
            for draw in chacha_block::<4>(self.key, counter.wrapping_add(i as u32)) {
                let centre = best.source as usize;
                let pick = |c: usize, size: usize, bits: u32| {
                    let low = c.saturating_sub(radius);
                    low + scale(bits << 16, (c + radius + 1).min(size) - low)
                };
                let sx = pick(centre % level_w, level_w, draw);
                let sy = pick(centre / level_w, self.level.h, draw >> 16);
                self.improve(&mut best, p, sy * level_w + sx);
                radius /= 2;
                if radius == 0 {
                    break;
                }
            }
            own[j] = best;
        }
        own
    }

    fn improve(&self, best: &mut Match, p: usize, source: usize) {
        if source != best.source as usize && self.level.is_source(source) {
            let distance = self.features.distance(p, source, best.distance);
            if distance < best.distance {
                *best = Match {
                    source: source as u32,
                    distance,
                };
            }
        }
    }
}

/// Map a uniform 32-bit draw to `0..n`.
fn scale(bits: u32, n: usize) -> usize {
    ((u64::from(bits) * n as u64) >> 32) as usize
}

/// ChaCha block (Bernstein 2008) with a zero nonce; ChaCha8 has four double rounds.
// shortcut: copy of the private block in source_pick.rs, share it once T-M06-02 is on main.
fn chacha_block<const DOUBLE_ROUNDS: usize>(key: &[u8; 32], counter: u32) -> [u32; 16] {
    let mut input = [0u32; 16];
    input[..4].copy_from_slice(&[0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574]);
    for (word, bytes) in input[4..12].iter_mut().zip(key.chunks_exact(4)) {
        *word = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    input[12] = counter;
    let mut s = input;
    for _ in 0..DOUBLE_ROUNDS {
        for [a, b, c, d] in [
            [0, 4, 8, 12],
            [1, 5, 9, 13],
            [2, 6, 10, 14],
            [3, 7, 11, 15],
            [0, 5, 10, 15],
            [1, 6, 11, 12],
            [2, 7, 8, 13],
            [3, 4, 9, 14],
        ] {
            for (rotate_d, rotate_b) in [(16, 12), (8, 7)] {
                s[a] = s[a].wrapping_add(s[b]);
                s[d] = (s[d] ^ s[a]).rotate_left(rotate_d);
                s[c] = s[c].wrapping_add(s[d]);
                s[b] = (s[b] ^ s[c]).rotate_left(rotate_b);
            }
        }
    }
    std::array::from_fn(|i| s[i].wrapping_add(input[i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-HEAL-006
    #[test]
    fn chacha_block_matches_the_published_20_round_vector() {
        // draft-nir-cfrg-chacha20-poly1305-04, vector 1 (first row).
        assert_eq!(
            chacha_block::<10>(&[0; 32], 0)[..4],
            [0xade0_b876, 0x903d_f1a0, 0xe56a_5d40, 0x28bd_8653]
        );
    }
}
