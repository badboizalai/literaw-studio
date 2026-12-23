// T-P04-10 — the committed dither mask is the generated one and is blue noise.
use golden_gen::bluenoise::{blue_noise_r16, blue_noise_ranks};

#[test]
fn asset_is_reproducible() {
    assert_eq!(
        blue_noise_r16(),
        include_bytes!("../../../assets/bluenoise64.r16")
    );
}

#[test]
fn ranks_are_a_permutation_without_low_frequencies() {
    let ranks = blue_noise_ranks();
    let mut sorted = ranks.clone();
    sorted.sort_unstable();
    assert!(sorted.into_iter().eq(0..4096));

    // Std-dev of the 8×8 block means; white noise gives 4096/√12/8 ≈ 148.
    let mut sums = [0.0f64; 64];
    for (i, r) in ranks.iter().enumerate() {
        sums[i / 64 / 8 * 8 + i % 64 / 8] += f64::from(*r);
    }
    let var = sums
        .iter()
        .map(|s| (s / 64.0 - 2047.5).powi(2))
        .sum::<f64>()
        / 64.0;
    assert!(var.sqrt() < 50.0, "block std-dev {}", var.sqrt());
}
