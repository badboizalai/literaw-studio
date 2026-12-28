//! Guaranteed limits of the `skin_tone` layer (`contracts/tone-presets.md` §2).

use literaw_color::{ColorError, measure::Mt0, oklab::OklabWork};

use super::{
    TonePreset,
    preset::{apply_tone_lch, preset_def, soften_highlight},
};

pub(super) const C_FLOOR_OK: f32 = 0.030;
const REFINE_STEPS: usize = 12;

/// Caps measured in Lab D50, except `c_floor_ok` (Oklab chroma).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneCaps {
    /// Largest per-pixel |Δh_ab| in degrees.
    pub max_dh_ab: f32,
    /// Allowed C*ab after/before.
    pub c_ratio: (f32, f32),
    /// Largest mean face-skin ΔL*.
    pub max_mean_dl_star: f32,
    /// Oklab chroma floor of the preset formula.
    pub c_floor_ok: f32,
    /// Mean C*ab floor: after ≥ min(before, this).
    pub c_mean_floor_ab: f32,
}

impl ToneCaps {
    /// Caps under the resolved context limit `max_delta_l` (8 by default, 4 corporate).
    #[must_use]
    pub const fn new(max_delta_l: f32) -> Self {
        Self {
            max_dh_ab: 4.0,
            c_ratio: (0.85, 1.10),
            max_mean_dl_star: max_delta_l.min(6.0),
            c_floor_ok: C_FLOOR_OK,
            c_mean_floor_ab: 12.0,
        }
    }

    fn allows_pixel(self, before: [f64; 3], after: [f64; 3]) -> bool {
        let before_c = before[1].hypot(before[2]);
        let after_c = after[1].hypot(after[2]);
        if before_c == 0.0 {
            return after_c == 0.0;
        }
        let delta_h = (after[2].atan2(after[1]) - before[2].atan2(before[1])).to_degrees();
        let delta_h = (delta_h + 180.0).rem_euclid(360.0) - 180.0;
        delta_h.abs() <= f64::from(self.max_dh_ab)
            && (f64::from(self.c_ratio.0)..=f64::from(self.c_ratio.1))
                .contains(&(after_c / before_c))
    }
}

/// Estimates the initial Amount from a predicted mean ΔL* at full strength.
/// The result still needs to be checked against measured Lab D50.
#[must_use]
pub fn effective_amount(requested: f32, predicted_mean_dl_star_at_1: f32, caps: &ToneCaps) -> f32 {
    if predicted_mean_dl_star_at_1 > 0.0 {
        requested.min(caps.max_mean_dl_star / predicted_mean_dl_star_at_1)
    } else {
        requested
    }
}

/// A sample in the canonical face ROI used to solve for one shared Amount.
#[derive(Debug, Clone, Copy)]
pub struct ToneSample {
    /// The input pixel in linear Rec.2020.
    pub pixel: [f32; 3],
    /// The normalized protection weight, which already includes mask alpha.
    pub weight: f32,
    /// The normalized face-mask alpha for the Lab D50 means.
    pub alpha: f32,
}

/// CPU reference for the locked preset, with one face's q90 and context caps.
pub struct ToneMapper {
    preset: TonePreset,
    q90_l: f32,
    caps: ToneCaps,
    oklab: OklabWork,
    measure: Mt0,
}

impl ToneMapper {
    /// Prepares the preset using q90 from the canonical face ROI and `ToneCaps::new`.
    ///
    /// # Errors
    /// Returns a color error if the P04 transform matrices cannot be constructed.
    pub fn new(preset: TonePreset, q90_l: f32, caps: ToneCaps) -> Result<Self, ColorError> {
        Ok(Self {
            preset,
            q90_l,
            caps,
            oklab: OklabWork::new()?,
            measure: Mt0::new()?,
        })
    }

    /// Applies the ROI's effective Amount with the same per-pixel caps used during the solve.
    #[must_use]
    pub fn apply(&self, pixel: [f32; 3], weight: f32, amount: f32) -> [f32; 3] {
        if self.preset == TonePreset::Keep || amount * weight == 0.0 {
            return pixel;
        }
        self.apply_measured(pixel, self.measure.mt1(pixel), weight, amount)
            .0
    }

    /// Chooses a measured Amount for the face and any associated body pixels.
    /// Pass the normalized requested Amount multiplied by layer opacity. An empty
    /// face or one with no mask coverage returns zero.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // f64 measurements seed the f32 Amount search
    pub fn effective_amount(&self, face: &[ToneSample], requested: f32) -> f32 {
        let total_alpha = face
            .iter()
            .map(|sample| f64::from(sample.alpha))
            .sum::<f64>();
        if requested == 0.0 || self.preset == TonePreset::Keep || total_alpha == 0.0 {
            return 0.0;
        }
        let before_lab: Vec<_> = face
            .iter()
            .map(|sample| self.measure.mt1(sample.pixel))
            .collect();
        let measure_amount = |amount| {
            let (mut delta_l, mut before_c, mut after_c) = (0.0, 0.0, 0.0);
            for (sample, &before) in face.iter().zip(&before_lab) {
                let (_, after) = self.apply_measured(sample.pixel, before, sample.weight, amount);
                let alpha = f64::from(sample.alpha);
                delta_l += alpha * (after[0] - before[0]);
                before_c += alpha * before[1].hypot(before[2]);
                after_c += alpha * after[1].hypot(after[2]);
            }
            let floor = before_c.min(total_alpha * f64::from(self.caps.c_mean_floor_ab));
            (delta_l / total_alpha, after_c >= floor)
        };
        let passes = |(delta_l, chroma_ok): (f64, bool)| {
            delta_l <= f64::from(self.caps.max_mean_dl_star) && chroma_ok
        };

        let full = measure_amount(requested);
        if passes(full) {
            return requested;
        }
        let estimate = effective_amount(
            requested,
            (full.0 / f64::from(requested)) as f32,
            &self.caps,
        );
        let (mut accepted, mut rejected) = (0.0_f32, requested);
        let mut amount = if estimate > 0.0 && estimate < requested {
            estimate
        } else {
            requested * 0.5
        };
        // The response need not be linear. Return only Amounts that passed the measurement.
        for _ in 0..REFINE_STEPS {
            if passes(measure_amount(amount)) {
                accepted = amount;
            } else {
                rejected = amount;
            }
            amount = accepted.midpoint(rejected);
        }
        accepted
    }

    #[allow(clippy::cast_possible_truncation)] // Oklab conversions use f64; the pixel pipeline uses f32
    fn apply_measured(
        &self,
        pixel: [f32; 3],
        before_lab: [f64; 3],
        weight: f32,
        amount: f32,
    ) -> ([f32; 3], [f64; 3]) {
        if amount * weight == 0.0 {
            return (pixel, before_lab);
        }
        let original = self.oklab.lch_from_work(pixel.map(f64::from));
        let [lightness, chroma, hue] = original;
        let row = preset_def(self.preset);
        let (next_l, next_c, next_hue) = apply_tone_lch(
            lightness as f32,
            chroma as f32,
            hue.to_degrees() as f32,
            weight,
            amount,
            row,
        );
        let next_l = f64::from(soften_highlight(
            next_l,
            self.q90_l,
            row.highlight_soft,
            amount,
            weight,
        ));
        let target_l = if lightness >= 1.0 {
            next_l.min(lightness)
        } else {
            next_l
        };
        let target = [
            target_l,
            f64::from(next_c),
            f64::from(next_hue).to_radians(),
        ];
        let render = |fraction| {
            let lch = std::array::from_fn(|i| original[i] + fraction * (target[i] - original[i]));
            let rgb = self.oklab.work_from_lch(lch).map(|c| c as f32);
            let lab = self.measure.mt1(rgb);
            // The f32 working-space write can round a diffuse highlight up.
            let no_lift =
                lightness < 1.0 || self.oklab.from_work(rgb.map(f64::from))[0] <= lightness;
            (no_lift && self.caps.allows_pixel(before_lab, lab)).then_some((rgb, lab))
        };

        if let Some(candidate) = render(1.0) {
            return candidate;
        }
        let mut best = (pixel, before_lab);
        let (mut accepted, mut rejected) = (0.0_f64, 1.0);
        for _ in 0..REFINE_STEPS {
            let fraction = accepted.midpoint(rejected);
            if let Some(candidate) = render(fraction) {
                accepted = fraction;
                best = candidate;
            } else {
                rejected = fraction;
            }
        }
        best
    }
}
