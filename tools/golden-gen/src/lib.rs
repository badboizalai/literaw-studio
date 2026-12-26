//! Synthetic test charts for golden tests and the N18 dither mask. No external images.
#![forbid(unsafe_code)]

pub mod bluenoise;
pub mod charts;
pub mod syn_edge;
pub mod syn_exp;
pub mod syn_hl;
pub mod syn_skin;
pub mod syn_wb;

/// `splitmix64` stream mapped to (0, 1]: the only randomness in the synthetic sets.
pub(crate) fn uniform(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        #[allow(clippy::cast_precision_loss)] // 53 bits
        let u = (((z ^ (z >> 31)) >> 11) + 1) as f64 / (1u64 << 53) as f64;
        u
    }
}

/// Standard normal sample (Box-Muller).
pub(crate) fn normal(u: &mut impl FnMut() -> f64) -> f64 {
    (-2.0 * u().ln()).sqrt() * (std::f64::consts::TAU * u()).cos()
}
