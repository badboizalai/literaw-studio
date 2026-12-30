//! Bright-ridge Frangi reference on the reduced eye ROI (SPEC-R04 §3.3).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use super::stats::{Histogram, join};

/// Frangi vesselness, one value per source sample, normalized by the ROI p99.
/// Uses scale-normalized Gaussian derivatives and clamp-to-edge boundaries.
/// Returns an empty plane if the dimensions do not describe the input.
#[must_use]
pub fn frangi_vesselness(a: &[f32], w: u32, h: u32, sigmas_px: &[f32]) -> Vec<f32> {
    let (w, h) = (w as usize, h as usize);
    if a.is_empty() || w.checked_mul(h) != Some(a.len()) {
        return Vec::new();
    }
    let mut v = vec![0.0_f32; a.len()];
    let source: Vec<_> = a
        .iter()
        .map(|&x| if x.is_finite() { x } else { 0.0 })
        .collect();
    let sigmas = sigmas_px
        .iter()
        .copied()
        .filter(|s| s.is_finite() && *s > 0.0);
    std::thread::scope(|scope| {
        let source = &source;
        let scales: Vec<_> = sigmas
            .map(|sigma| scope.spawn(move || response_at_scale(source, w, h, sigma)))
            .collect();
        for scale in scales {
            for (v, response) in v.iter_mut().zip(join(scale)) {
                *v = v.max(response);
            }
        }
    });
    let p99 = Histogram::new(v.iter().copied().map(f64::from))
        .map_or(0.0, |hist| hist.percentile(99) as f32);
    for x in &mut v {
        *x = if p99 > 0.0 { (*x / p99).min(1.0) } else { 0.0 };
    }
    v
}

fn response_at_scale(a: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let eigen: Vec<_> = hessian_at_scale(a, w, h, sigma)
        .into_iter()
        .map(|[xx, xy, yy]| {
            let trace = f32::midpoint(xx, yy);
            let gap = f32::midpoint(xx, -yy).hypot(xy);
            let (lo, hi) = (trace - gap, trace + gap);
            let (small, large) = if lo.abs() > hi.abs() {
                (hi, lo)
            } else {
                (lo, hi)
            };
            (small, large, small.hypot(large))
        })
        .collect();
    let max_s = eigen.iter().map(|x| x.2).fold(0.0, f32::max);
    eigen
        .into_iter()
        .map(|(small, large, s)| {
            if max_s > 0.0 && large < 0.0 {
                let rb = small / large;
                let strength = s / max_s;
                // beta = 0.5, c = 0.5 * max_s at this scale.
                (-2.0 * rb * rb).exp() * -(-2.0 * strength * strength).exp_m1()
            } else {
                0.0
            }
        })
        .collect()
}

fn hessian_at_scale(a: &[f32], w: usize, h: usize, sigma: f32) -> Vec<[f32; 3]> {
    let radius = ((3.0 * sigma).ceil() as usize).min(w.max(h).saturating_mul(3));
    let mut gaussian: Vec<_> = (0..=radius)
        .map(|x| {
            let t = x as f32 / sigma;
            (-0.5 * t * t).exp()
        })
        .collect();
    let norm = gaussian[0] + 2.0 * gaussian[1..].iter().sum::<f32>();
    for g in &mut gaussian {
        *g /= norm;
    }
    let kernel: Vec<_> = gaussian[1..]
        .iter()
        .enumerate()
        .map(|(i, &g)| {
            let x = (i + 1) as f32 / sigma;
            if g == 0.0 {
                [0.0; 3]
            } else {
                [g, g * x, g * (x * x - 1.0)]
            }
        })
        .collect();

    // First pass computes G, sigma*G' and sigma²*G'' and transposes for the column pass.
    let mut transposed = [vec![0.0; a.len()], vec![0.0; a.len()], vec![0.0; a.len()]];
    let mut padded = vec![0.0; w.max(h) + 2 * radius];
    let mut row = [vec![0.0; w], vec![0.0; w], vec![0.0; w]];
    for (y, line) in a.chunks_exact(w).enumerate() {
        let padding = extend(line, &mut padded, radius);
        let [g, dx, dxx] = &mut row;
        for (dst, &x) in g.iter_mut().zip(line) {
            *dst = gaussian[0] * x;
        }
        dx.fill(0.0);
        dxx.fill(0.0);
        for (i, &[smooth, first, second]) in kernel.iter().enumerate() {
            let (lo, hi) = taps(padding, radius, w, i + 1);
            for ((dst, &left), &right) in g.iter_mut().zip(lo).zip(hi) {
                *dst += smooth * (left + right);
            }
            for ((dst, &left), &right) in dx.iter_mut().zip(lo).zip(hi) {
                *dst += first * (right - left);
            }
            for (((dst, &left), &right), &mid) in dxx.iter_mut().zip(lo).zip(hi).zip(line) {
                // Zero DC response for the truncated sampled second derivative.
                *dst += second * ((left - mid) + (right - mid));
            }
        }
        for (plane, samples) in transposed.iter_mut().zip(&row) {
            for (x, &value) in samples.iter().enumerate() {
                plane[x * h + y] = value;
            }
        }
    }

    let mut output = vec![[0.0; 3]; a.len()];
    let [mut xx, mut xy, mut yy] = row.map(|mut r| {
        r.resize(h, 0.0);
        r
    });
    for x in 0..w {
        let column = |plane: usize| &transposed[plane][x * h..(x + 1) * h];
        let padding = extend(column(2), &mut padded, radius);
        for (dst, value) in xx.iter_mut().zip(column(2)) {
            *dst = gaussian[0] * value;
        }
        for (i, &[smooth, _, _]) in kernel.iter().enumerate() {
            let (lo, hi) = taps(padding, radius, h, i + 1);
            for ((dst, &top), &bottom) in xx.iter_mut().zip(lo).zip(hi) {
                *dst += smooth * (top + bottom);
            }
        }
        let padding = extend(column(1), &mut padded, radius);
        xy.fill(0.0);
        for (i, &[_, first, _]) in kernel.iter().enumerate() {
            let (lo, hi) = taps(padding, radius, h, i + 1);
            for ((dst, &top), &bottom) in xy.iter_mut().zip(lo).zip(hi) {
                *dst += first * (bottom - top);
            }
        }
        let padding = extend(column(0), &mut padded, radius);
        yy.fill(0.0);
        for (i, &[_, _, second]) in kernel.iter().enumerate() {
            let (lo, hi) = taps(padding, radius, h, i + 1);
            for (((dst, &top), &bottom), &mid) in yy.iter_mut().zip(lo).zip(hi).zip(column(0)) {
                *dst += second * ((top - mid) + (bottom - mid));
            }
        }
        for y in 0..h {
            output[y * w + x] = [xx[y], xy[y], yy[y]];
        }
    }
    output
}

fn extend<'a>(line: &[f32], buffer: &'a mut [f32], radius: usize) -> &'a [f32] {
    let end = radius + line.len();
    let padded = &mut buffer[..end + radius];
    padded[..radius].fill(line[0]);
    padded[radius..end].copy_from_slice(line);
    padded[end..].fill(line[line.len() - 1]);
    padded
}

fn taps(line: &[f32], radius: usize, len: usize, offset: usize) -> (&[f32], &[f32]) {
    let (left, right) = (radius - offset, radius + offset);
    (&line[left..left + len], &line[right..right + len])
}

// IEEE binary16 encoding for the nonnegative, unit-interval vesselness plane.
pub(super) fn vesselness_to_bits(x: f32) -> u16 {
    if x < 2.0_f32.powi(-14) {
        return (x * 16_777_216.0).round_ties_even() as u16;
    }
    let bits = x.to_bits();
    let rounding = 0xfff + ((bits >> 13) & 1);
    (((bits + rounding) >> 13) - (112 << 10)) as u16
}

/// Decodes one IEEE binary16 sample from a prepared vesselness plane.
#[must_use]
pub fn vesselness_from_bits(bits: u16) -> f32 {
    if bits < 1024 {
        f32::from(bits) / 16_777_216.0
    } else {
        f32::from_bits((u32::from(bits) + (112 << 10)) << 13)
    }
}
