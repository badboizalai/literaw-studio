//! 64×64 tiling blue-noise mask for the N18 dither (SPEC-P04 plan §3.8), by void-and-cluster
//! (R. Ulichney, "The void-and-cluster method for dither array generation", 1993). Written from the
//! paper; the generated asset is under the project licence.

// Indices are < 4096 and the kernel fits 2^32, so the casts are exact.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

const N: usize = 64;
const LEN: usize = N * N;
/// Filter width recommended by the paper.
const SIGMA: f64 = 1.5;

#[derive(Clone)]
struct Pattern {
    on: Vec<bool>,
    /// Toroidal Gaussian sum over the set pixels, in fixed point: exact, so every platform
    /// produces the same mask.
    energy: Vec<u64>,
    kernel: Vec<u64>,
}

impl Pattern {
    fn new() -> Self {
        let wrap = |v: usize| v.min(N - v) as f64;
        let kernel = (0..LEN)
            .map(|i| {
                let d2 = wrap(i % N).powi(2) + wrap(i / N).powi(2);
                ((-d2 / (2.0 * SIGMA * SIGMA)).exp() * f64::from(u32::MAX)).round() as u64
            })
            .collect();
        Self {
            on: vec![false; LEN],
            energy: vec![0; LEN],
            kernel,
        }
    }

    fn toggle(&mut self, p: usize) {
        self.on[p] = !self.on[p];
        for (q, e) in self.energy.iter_mut().enumerate() {
            let dx = (q % N + N - p % N) % N;
            let dy = (q / N + N - p / N) % N;
            let k = self.kernel[dy * N + dx];
            *e = if self.on[p] { *e + k } else { *e - k };
        }
    }

    /// The set pixel with the most energy.
    fn tightest_cluster(&self) -> usize {
        let set = (0..LEN).filter(|&i| self.on[i]);
        set.max_by_key(|&i| self.energy[i]).unwrap_or(0)
    }

    /// The clear pixel with the least energy.
    fn largest_void(&self) -> usize {
        let clear = (0..LEN).filter(|&i| !self.on[i]);
        clear.min_by_key(|&i| self.energy[i]).unwrap_or(0)
    }
}

/// Rank of every pixel, a permutation of `0..4096`, row-major.
#[must_use]
pub fn blue_noise_ranks() -> Vec<u16> {
    let mut p = Pattern::new();
    let ones = LEN / 10;
    let mut state: u32 = 1;
    let mut placed = 0;
    while placed < ones {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let i = (state >> 20) as usize;
        if !p.on[i] {
            p.toggle(i);
            placed += 1;
        }
    }
    loop {
        let cluster = p.tightest_cluster();
        p.toggle(cluster);
        let void = p.largest_void();
        p.toggle(void);
        if void == cluster {
            break;
        }
    }
    let mut ranks = vec![0; LEN];
    let mut shrinking = p.clone();
    for rank in (0..ones).rev() {
        let i = shrinking.tightest_cluster();
        shrinking.toggle(i);
        ranks[i] = rank as u16;
    }
    // Phases 2 and 3 of the paper pick the same pixel: with a fixed total energy, the tightest
    // cluster of clear pixels is the largest void.
    for rank in ones..LEN {
        let i = p.largest_void();
        p.toggle(i);
        ranks[i] = rank as u16;
    }
    ranks
}

/// `assets/bluenoise64.r16`: little-endian binary16 thresholds `(2k + 1) / 2048`, `k = rank / 4`.
/// 1024 levels, because finer ones are not exact in binary16 and the top one would round to 1.
#[must_use]
pub fn blue_noise_r16() -> Vec<u8> {
    blue_noise_ranks()
        .into_iter()
        .flat_map(|rank| {
            let v = f32::from(rank / 4 * 2 + 1) / 2048.0;
            // Rebias the exponent (127 → 15), then drop the 13 extra mantissa bits (all zero).
            let bits = (v * 2f32.powi(-112)).to_bits() >> 13;
            (bits as u16).to_le_bytes()
        })
        .collect()
}
