//! Mask-normalized Gaussian convolution with zero support beyond the image.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

type Pair = [f64; 2];
const COLUMN_GROUP: usize = 16;

/// Gaussian for coarse bands and statistics. Uses the order-four 1998 VYV
/// approximation above 4 px, and a finite kernel otherwise.
///
/// # Panics
/// Panics if either plane disagrees with the dimensions or sigma is invalid.
#[must_use]
pub fn normalized_gaussian(x: &[f32], s: &[f32], w: u32, h: u32, sigma_px: f32) -> Vec<f32> {
    gaussian(x, s, w, h, sigma_px, sigma_px > 4.0)
}

/// Gaussian for B0. Tile callers need a halo of at least ceil(3 × sigma) pixels.
///
/// # Panics
/// Panics if either plane disagrees with the dimensions or sigma is invalid.
#[must_use]
pub fn fine_gaussian(x: &[f32], s: &[f32], w: u32, h: u32, sigma_px: f32) -> Vec<f32> {
    gaussian(x, s, w, h, sigma_px, false)
}

fn gaussian(x: &[f32], s: &[f32], w: u32, h: u32, sigma_px: f32, recursive: bool) -> Vec<f32> {
    let (w, h) = (w as usize, h as usize);
    assert_eq!(x.len(), w * h);
    assert_eq!(s.len(), x.len());
    assert!(sigma_px.is_finite() && sigma_px >= 0.0);
    if x.is_empty() {
        return Vec::new();
    }
    let sigma = f64::from(sigma_px);
    let filter = if recursive {
        Filter::Recursive(Recursive::new(sigma))
    } else {
        Filter::Finite(finite_kernel(
            sigma,
            (3.0 * sigma).ceil() as usize,
            w.max(h),
        ))
    };
    let mut scratch = vec![[0.0; 2]; filter.scratch_len(w.max(h))];
    let mut line = vec![[0.0; 2]; w];
    let mut horizontal = Vec::with_capacity(x.len());
    for (pixels, weights) in x.chunks_exact(w).zip(s.chunks_exact(w)) {
        for ((sample, &x), &s) in line.iter_mut().zip(pixels).zip(weights) {
            // A zero weight excludes even nonfinite image values.
            *sample = if s > 0.0 {
                [f64::from(x) * f64::from(s), f64::from(s)]
            } else {
                [0.0; 2]
            };
        }
        filter.line(&mut line, &mut scratch);
        horizontal.extend(line.iter().map(|&[n, d]| [n as f32, d as f32]));
    }

    // Filter contiguous columns in small groups to keep the transposed
    // samples in cache without allocating a second full-size plane.
    let mut columns = vec![[0.0; 2]; COLUMN_GROUP.min(w) * h];
    let mut output = vec![0.0; x.len()];
    for start in (0..w).step_by(COLUMN_GROUP) {
        let end = (start + COLUMN_GROUP).min(w);
        let columns = &mut columns[..(end - start) * h];
        for (row, src) in horizontal.chunks_exact(w).enumerate() {
            for (col, &[n, d]) in src[start..end].iter().enumerate() {
                columns[col * h + row] = [f64::from(n), f64::from(d)];
            }
        }
        for col in columns.chunks_exact_mut(h) {
            filter.line(col, &mut scratch);
        }
        for (row, dst) in output.chunks_exact_mut(w).enumerate() {
            for (col, sample) in dst[start..end].iter_mut().enumerate() {
                let [num, den] = columns[col * h + row];
                *sample = (num / den.max(1e-4)) as f32;
            }
        }
    }
    output
}

enum Filter {
    Finite(Vec<f64>),
    Recursive(Recursive),
}

impl Filter {
    fn scratch_len(&self, width: usize) -> usize {
        match self {
            Self::Finite(half) => width + 2 * (half.len() - 1),
            Self::Recursive(_) => width,
        }
    }

    fn line(&self, line: &mut [Pair], scratch: &mut [Pair]) {
        match self {
            Self::Finite(half) => finite_line(line, half, scratch),
            Self::Recursive(filter) => filter.line(line, scratch),
        }
    }
}

#[allow(clippy::cast_precision_loss)]
fn finite_kernel(sigma: f64, radius: usize, max_width: usize) -> Vec<f64> {
    // Taps beyond the image width multiply zero, but still count in normalization.
    let mut half = vec![1.0];
    let mut sum = 1.0;
    for i in 1..=radius {
        let weight = (-0.5 * (i as f64 / sigma).powi(2)).exp();
        sum += 2.0 * weight;
        if i < max_width {
            half.push(weight);
        }
    }
    for weight in &mut half {
        *weight /= sum;
    }
    half
}

fn finite_line(line: &mut [Pair], half: &[f64], scratch: &mut [Pair]) {
    let radius = (half.len() - 1).min(line.len() - 1);
    let has_signal = |&[num, den]: &Pair| num != 0.0 || den != 0.0;
    let Some(first) = line.iter().position(has_signal) else {
        return;
    };
    let last = line.len() - line.iter().rev().position(has_signal).unwrap_or(0);
    let start = first.saturating_sub(radius);
    let end = (last + radius).min(line.len());
    let padded = &mut scratch[..line.len() + 2 * radius];
    padded[..radius].fill([0.0; 2]);
    padded[radius..radius + line.len()].copy_from_slice(line);
    padded[radius + line.len()..].fill([0.0; 2]);

    let weights = &half[1..=radius];
    for (out, window) in line[start..end]
        .iter_mut()
        .zip(padded[start..end + 2 * radius].windows(2 * radius + 1))
    {
        let [n, d] = window[radius];
        let mut sum = [half[0] * n, half[0] * d];
        for ((&[ln, ld], &[rn, rd]), &weight) in window[..radius]
            .iter()
            .rev()
            .zip(&window[radius + 1..])
            .zip(weights)
        {
            sum[0] += weight * (ln + rn);
            sum[1] += weight * (ld + rd);
        }
        *out = sum;
    }
}

/// Two conjugate-pole sections in each direction. Evaluating the partial
/// fractions of A(z)A(z^-1) gives the same kernel as a forward/backward cascade.
/// Both directions start with zero history, so edge samples need no warm-up.
struct Recursive {
    sections: [Section; 2],
    center: f64,
}

struct Section {
    input: f64,
    previous_input: f64,
    feedback: [f64; 2],
}

impl Recursive {
    fn poles(q: f64) -> [[f64; 2]; 2] {
        // Van Vliet, Young, Verbeek (1998), Table 1. Scale the inverse poles d^(-1/q).
        [[1.13228_f64, 1.28114_f64], [1.78534, 0.46763]].map(|[real, imag]| {
            let r = (-real.hypot(imag).ln() / q).exp();
            let (sin, cos) = (-imag.atan2(real) / q).sin_cos();
            [r * cos, r * sin]
        })
    }

    fn new(sigma: f64) -> Self {
        // Eq. 45–47 in Getreuer (2013): var(h) = sum 2p/(1-p)^2, p = 1/d^(1/q).
        let (mut lo, mut hi) = (1.0, 2.0 * sigma);
        for _ in 0..48 {
            let q = f64::midpoint(lo, hi);
            let variance: f64 = Self::poles(q)
                .into_iter()
                .map(|[a, b]| {
                    let c = 1.0 - a;
                    4.0 * (a * (c * c - b * b) - 2.0 * c * b * b) / (c * c + b * b).powi(2)
                })
                .sum();
            if variance < sigma * sigma {
                lo = q;
            } else {
                hi = q;
            }
        }
        let pairs = Self::poles(f64::midpoint(lo, hi));
        let poles = pairs
            .into_iter()
            .flat_map(|[real, imag]| [[real, imag], [real, -imag]]);
        let gain: f64 = pairs
            .iter()
            .map(|&[real, imag]| (1.0 - real).powi(2) + imag * imag)
            .product();
        let sections = std::array::from_fn(|pair| {
            // Residue for 1/(1-p/z): remove that factor and evaluate at z=p.
            // The conjugate residue supplies the other half of the real section.
            let [pr, pi] = pairs[pair];
            let mut denominator = [1.0, 0.0];
            for (j, pole) in poles.clone().enumerate() {
                let [r, im] = complex_mul(pole, [pr, pi]);
                denominator = complex_mul(denominator, [1.0 - r, -im]);
                if j != 2 * pair {
                    let [r, im] = complex_mul(pole, [pr, -pi]);
                    let norm = pr * pr + pi * pi;
                    denominator = complex_mul(denominator, [1.0 - r / norm, -im / norm]);
                }
            }
            let [dr, di] = denominator;
            let [real, imag] = [dr, -di].map(|v| gain * gain * v / (dr * dr + di * di));
            Section {
                input: 2.0 * real,
                previous_input: -2.0 * (real * pr + imag * pi),
                feedback: [2.0 * pr, -(pr * pr + pi * pi)],
            }
        });
        Self {
            center: sections[0].input + sections[1].input,
            sections,
        }
    }

    fn line(&self, line: &mut [Pair], scratch: &mut [Pair]) {
        let scratch = &mut scratch[..line.len()];
        let mut step = self.steps();
        for (&sample, out) in line.iter().zip(scratch.iter_mut()) {
            let value = step(sample);
            *out = std::array::from_fn(|i| value[i] - self.center * sample[i]);
        }
        let mut step = self.steps();
        for (sample, &forward) in line.iter_mut().zip(scratch.iter()).rev() {
            let reverse = step(*sample);
            *sample = std::array::from_fn(|i| forward[i] + reverse[i]);
        }
    }

    fn steps(&self) -> impl FnMut(Pair) -> Pair + '_ {
        let mut previous = [0.0; 2];
        let mut history = [[[0.0; 2]; 2]; 2];
        move |sample| {
            let outputs = std::array::from_fn::<_, 2, _>(|s| {
                let section = &self.sections[s];
                let [last, before] = history[s];
                let next = std::array::from_fn(|i| {
                    section.input * sample[i]
                        + section.previous_input * previous[i]
                        + section.feedback[0] * last[i]
                        + section.feedback[1] * before[i]
                });
                history[s] = [next, last];
                next
            });
            previous = sample;
            std::array::from_fn(|i| outputs[0][i] + outputs[1][i])
        }
    }
}

fn complex_mul([a, b]: Pair, [c, d]: Pair) -> Pair {
    [a * c - b * d, a * d + b * c]
}
