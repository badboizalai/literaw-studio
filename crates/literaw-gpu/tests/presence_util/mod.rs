//! Uniform N10 dùng chung cho test parity và benchmark (T-P05-18).

use literaw_core::nodes::presence::{
    HazeStats, PRESENCE_CONSTS_V1 as K, PresenceParamsGpu, PresenceResolved, SKIN_BAND_V1 as SKIN,
};

/// `PresenceParamsGpu` at a level whose long edge is `long_edge_px`, for a frame starting at (0, 0).
pub fn params(p: &PresenceResolved, haze: &HazeStats, long_edge_px: f32) -> PresenceParamsGpu {
    let sigma1 = (K.tex_sigma1_rel * long_edge_px).max(0.5);
    let [r, g, b] = haze.atmos;
    PresenceParamsGpu {
        k: [p.k_tex, p.k_clar, p.dehaze, f32::from(p.skin_protect)],
        tex: [
            sigma1,
            sigma1 * K.tex_ratio,
            K.tex_edge_tau,
            K.gain_clamp_log2,
        ],
        clar: [K.clar_mid_sigma, K.skin_protect_factor, 0.0, 0.0],
        haze: [haze.norm_s, K.haze_omega, K.haze_t0, K.haze_neg_veil],
        atmos: [r, g, b, 0.0],
        skin: [
            SKIN.h_center_deg.to_radians(),
            SKIN.h_core.to_radians(),
            SKIN.h_edge.to_radians(),
            0.0,
        ],
        skin_c: [SKIN.c_lo.0, SKIN.c_lo.1, SKIN.c_hi.0, SKIN.c_hi.1],
        skin_l: [SKIN.l_lo.0, SKIN.l_lo.1, SKIN.l_hi.0, SKIN.l_hi.1],
        grid: [0.0; 4],
        roi: [0; 4],
    }
}
