//! OETF/EOTF pairs (SPEC-P04 plan §3.8). `encode` = linear → encoded (OETF),
//! `decode` = encoded → linear (EOTF). Negative inputs clamp to 0; NaN propagates.

/// Supported transfer functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    /// IEC 61966-2-1 sRGB (also Display P3).
    Srgb,
    /// AdobeRGB (1998)-compatible, γ = 563/256.
    AdobeRgb,
    /// Rec.2020 output, pure γ 2.4 (Q-P04-11).
    Rec2020,
    /// ProPhoto/ROMM, γ 1.8 with linear toe 1/512 (internal only).
    ProPhoto,
}

const ADOBE_GAMMA: f64 = 563.0 / 256.0;

impl Transfer {
    /// Display P3 shares the sRGB transfer function.
    pub const DISPLAY_P3: Transfer = Transfer::Srgb;

    /// Linear → encoded.
    pub fn encode(self, l: f64) -> f64 {
        let l = l.max(0.0);
        match self {
            Transfer::Srgb => {
                if l <= 0.0031308 {
                    12.92 * l
                } else {
                    1.055 * l.powf(1.0 / 2.4) - 0.055
                }
            }
            Transfer::AdobeRgb => l.powf(1.0 / ADOBE_GAMMA),
            Transfer::Rec2020 => l.powf(1.0 / 2.4),
            Transfer::ProPhoto => {
                if l < 1.0 / 512.0 {
                    16.0 * l
                } else {
                    l.powf(1.0 / 1.8)
                }
            }
        }
    }

    /// Encoded → linear.
    pub fn decode(self, e: f64) -> f64 {
        let e = e.max(0.0);
        match self {
            Transfer::Srgb => {
                if e <= 0.04045 {
                    e / 12.92
                } else {
                    ((e + 0.055) / 1.055).powf(2.4)
                }
            }
            Transfer::AdobeRgb => e.powf(ADOBE_GAMMA),
            Transfer::Rec2020 => e.powf(2.4),
            Transfer::ProPhoto => {
                if e < 16.0 / 512.0 {
                    e / 16.0
                } else {
                    e.powf(1.8)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::cast_precision_loss)]

    use super::*;

    fn max_round_trip(t: Transfer, n: usize) -> f64 {
        (0..=n)
            .map(|i| {
                let x = i as f64 / n as f64;
                (t.decode(t.encode(x)) - x)
                    .abs()
                    .max((t.encode(t.decode(x)) - x).abs())
            })
            .fold(0.0, f64::max)
    }

    // TC-UNIT-COLOR-007
    #[test]
    fn srgb_round_trip_full_range() {
        assert!(max_round_trip(Transfer::Srgb, 100_000) < 1e-6);
    }

    // TC-UNIT-COLOR-007
    #[test]
    fn srgb_known_points() {
        assert!((Transfer::Srgb.encode(0.0031308) - 0.04045).abs() < 1e-5);
        assert!((Transfer::Srgb.encode(1.0) - 1.0).abs() < 1e-12);
        assert!((Transfer::Srgb.encode(0.18) - 0.461356).abs() < 1e-6);
        assert_eq!(Transfer::Srgb.encode(-1.0), 0.0);
    }

    // TC-UNIT-COLOR-008
    #[test]
    fn p3_adobe_rec2020_prophoto_round_trip() {
        for t in [
            Transfer::DISPLAY_P3,
            Transfer::AdobeRgb,
            Transfer::Rec2020,
            Transfer::ProPhoto,
        ] {
            assert!(max_round_trip(t, 100_000) < 1e-5, "{t:?}");
        }
        assert!((Transfer::ProPhoto.encode(1.0) - 1.0).abs() < 1e-12);
        assert!((Transfer::Rec2020.encode(0.5) - 0.5f64.powf(1.0 / 2.4)).abs() < 1e-12);
    }
}
