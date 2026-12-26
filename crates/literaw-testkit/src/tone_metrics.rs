//! Tone metrics of SPEC-P05 (golden-manifest `measurement`): angular error, halo, texture energy.

/// `acos(a·b / |a||b|)` in degrees, computed with `atan2` so identical vectors give exactly 0.
#[must_use]
pub fn angular_error_deg(a: [f64; 3], b: [f64; 3]) -> f64 {
    let cross = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let norm = cross.iter().map(|v| v * v).sum::<f64>().sqrt();
    norm.atan2(dot).to_degrees()
}

/// Halo of an edge (plan §4.4): `max |L*(d) − L*_plateau|` over `d ∈ [2, 64]` px, worst side.
///
/// `dist` is the signed distance of a pixel to the edge in px. The profile `L*(d)` is the mean
/// of 1 px distance bins; the plateau is the median of the bins at `d ∈ [0.10, 0.15]·LE`
/// (`LE` = long edge). A side that never gets that far (inside of the `r = 0.1·LE` circle)
/// uses its farthest third instead. Returns 0 when the image holds no edge pixels.
///
/// # Panics
/// If `lstar.len() != width * height`.
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // pixel distances are small and non-negative here
pub fn halo(lstar: &[f32], width: usize, height: usize, dist: impl Fn(usize, usize) -> f64) -> f64 {
    assert_eq!(lstar.len(), width * height);
    let le = width.max(height) as f64;
    // Per side: (sum, count) of bin `floor(|d|)`.
    let mut sides = [Vec::<(f64, u32)>::new(), Vec::new()];
    for (i, &v) in lstar.iter().enumerate() {
        let d = dist(i % width, i / width);
        let bins = &mut sides[usize::from(d > 0.0)];
        let k = d.abs() as usize;
        if k >= bins.len() {
            bins.resize(k + 1, (0.0, 0));
        }
        bins[k].0 += f64::from(v);
        bins[k].1 += 1;
    }
    let mut worst = 0.0_f64;
    for bins in &sides {
        let profile: Vec<Option<f64>> = bins
            .iter()
            .map(|&(s, n)| (n > 0).then(|| s / f64::from(n)))
            .collect();
        let len = profile.len() as f64;
        let (from, to) = if len > 0.15 * le {
            (0.10 * le, 0.15 * le)
        } else {
            (len * 2.0 / 3.0, len)
        };
        let mut flat: Vec<f64> = profile
            .iter()
            .enumerate()
            .filter(|(k, _)| (from..=to).contains(&(*k as f64)))
            .filter_map(|(_, v)| *v)
            .collect();
        if flat.is_empty() {
            continue;
        }
        flat.sort_by(f64::total_cmp);
        let plateau = 0.5 * (flat[(flat.len() - 1) / 2] + flat[flat.len() / 2]);
        for v in profile.iter().take(65).skip(2).flatten() {
            worst = worst.max((v - plateau).abs());
        }
    }
    worst
}

/// Separable Gaussian blur, radius `⌈3σ⌉`, edges clamped.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)] // image indices and radii are tiny
fn blur(src: &[f32], width: usize, height: usize, sigma: f64) -> Vec<f32> {
    let r = (3.0 * sigma).ceil() as isize;
    let mut kernel: Vec<f64> = (-r..=r)
        .map(|k| (-0.5 * (k as f64 / sigma).powi(2)).exp())
        .collect();
    let sum: f64 = kernel.iter().sum();
    for k in &mut kernel {
        *k /= sum;
    }
    let pass = |img: &[f32], (dx, dy): (isize, isize)| -> Vec<f32> {
        (0..width * height)
            .map(|i| {
                let (x, y) = ((i % width) as isize, (i / width) as isize);
                kernel
                    .iter()
                    .zip(-r..=r)
                    .map(|(w, k)| {
                        let xx = (x + k * dx).clamp(0, width as isize - 1) as usize;
                        let yy = (y + k * dy).clamp(0, height as isize - 1) as usize;
                        w * f64::from(img[yy * width + xx])
                    })
                    .sum::<f64>() as f32
            })
            .collect()
    };
    pass(&pass(src, (1, 0)), (0, 1))
}

/// Texture energy (golden-manifest): `Σ D_t²` over `mask`, `D_t = G_σ1 * ℓ − G_σ2 * ℓ`
/// (σ₁, σ₂ per plan §5.3, chosen by the caller).
///
/// # Panics
/// If `ell` or `mask` do not have `width * height` entries.
#[must_use]
pub fn texture_energy(
    ell: &[f32],
    width: usize,
    height: usize,
    sigma1: f64,
    sigma2: f64,
    mask: &[bool],
) -> f64 {
    assert!(ell.len() == width * height && mask.len() == ell.len());
    blur(ell, width, height, sigma1)
        .iter()
        .zip(blur(ell, width, height, sigma2))
        .zip(mask)
        .filter(|(_, m)| **m)
        .map(|((a, b), _)| f64::from(a - b).powi(2))
        .sum()
}
