//! CPU skin_tone application (REQ-R03-01/09/20).

use literaw_color::{
    ColorError,
    measure::{Mt0, delta_e_2000},
    skin::protect_weight,
};

use super::{ApplyTo, SkinToneParams, ToneCaps, ToneMapper, ToneSample};

const MAX_FACE_NECK_INCREASE: f64 = 0.5;
const REFINE_STEPS: usize = 12;

/// Effective mask scope for one selected face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToneScope {
    /// The selected face and the trusted global body plane.
    AllSkin,
    /// Only the selected face.
    FaceOnly,
    /// Face-only rendering, with the `body_mask_unavailable` notice.
    BodyMaskUnavailable,
}

impl ToneScope {
    /// The global body plane is usable only for one face and with trustworthy A04 data.
    #[must_use]
    pub const fn resolve(apply_to: ApplyTo, face_count: usize, reliable_body: bool) -> Self {
        match apply_to {
            ApplyTo::FaceOnly => Self::FaceOnly,
            ApplyTo::AllSkin if face_count == 1 && reliable_body => Self::AllSkin,
            ApplyTo::AllSkin => Self::BodyMaskUnavailable,
        }
    }

    /// Compute once on the linear Rec.2020 input to N15 and reuse in the ROI solve and render.
    /// Pass the A04 alpha of the selected face (resolved through `face_owner` where needed),
    /// the global body alpha and the A04 protect alpha, all normalized to `[0, 1]`.
    #[must_use]
    pub fn weight(
        self,
        n15_input: [f32; 3],
        face_alpha: f32,
        body_alpha: f32,
        protect_alpha: f32,
    ) -> f32 {
        let skin_alpha = if self == Self::AllSkin {
            face_alpha.max(body_alpha)
        } else {
            face_alpha
        };
        // A04 face_skin already respects this upper bound. The body plane can overlap it.
        let alpha = skin_alpha.min(1.0 - protect_alpha);
        if alpha > 0.0 {
            protect_weight(n15_input, Some(alpha))
        } else {
            0.0
        }
    }
}

/// A preset and one measured Amount, shared by face/body and by preview/export.
pub struct ToneApplication {
    mapper: ToneMapper,
    amount: f32,
    face_neck_de: Option<[f64; 2]>,
}

impl ToneApplication {
    /// Prepare on the canonical reduced ROI of the layer input. The two slices contain
    /// the selected face's `FaceSkin` and `Neck` samples respectively, with their region
    /// alphas and cached weights from [`ToneScope::weight`]. Use an empty slice for an
    /// unavailable or insufficiently sampled region. q90 is the face's Oklab lightness.
    ///
    /// # Errors
    /// Returns a color error if a P04 transform cannot be constructed.
    pub fn prepare(
        params: &SkinToneParams,
        enabled: bool,
        opacity: u8,
        scope: ToneScope,
        roi: [&[ToneSample]; 2],
        q90_l: f32,
        caps: ToneCaps,
    ) -> Result<Self, ColorError> {
        let mapper = ToneMapper::new(params.preset, q90_l, caps)?;
        let requested = if enabled {
            (f32::from(params.amount) / 100.0) * (f32::from(opacity) / 100.0)
        } else {
            0.0
        };
        let face = roi[0];
        let mut amount = mapper.effective_amount(face, requested);
        let total_alpha = roi.map(|samples| samples.iter().map(|s| f64::from(s.alpha)).sum());
        let mut face_neck_de = None;
        if total_alpha.iter().all(|&total| total > 0.0) {
            let mt = Mt0::new()?;
            let measure_de = |amount| {
                let [face, neck] = std::array::from_fn(|i| {
                    mean_lab(&mt, roi[i], total_alpha[i], |s| {
                        mapper.apply(s.pixel, s.weight, amount)
                    })
                });
                delta_e_2000(face, neck)
            };
            let before = measure_de(0.0);
            let mut after = if amount > 0.0 {
                measure_de(amount)
            } else {
                before
            };
            if scope == ToneScope::AllSkin && after - before > MAX_FACE_NECK_INCREASE {
                let (mut accepted, mut rejected) = (0.0_f32, amount);
                after = before;
                for _ in 0..REFINE_STEPS {
                    let candidate = accepted.midpoint(rejected);
                    // Recheck the face caps at the candidate. The measured response can be nonlinear.
                    if mapper.effective_amount(face, candidate) < candidate {
                        rejected = candidate;
                        continue;
                    }
                    let de = measure_de(candidate);
                    if de - before <= MAX_FACE_NECK_INCREASE {
                        accepted = candidate;
                        after = de;
                    } else {
                        rejected = candidate;
                    }
                }
                amount = accepted;
            }
            face_neck_de = Some([before, after]);
        }
        Ok(Self {
            mapper,
            amount,
            face_neck_de,
        })
    }

    /// Effective normalized Amount, including layer opacity.
    #[must_use]
    pub fn amount(&self) -> f32 {
        self.amount
    }

    /// ΔE00 between mean face and neck Lab D50, before and after this preset layer.
    #[must_use]
    pub fn face_neck_de(&self) -> Option<[f64; 2]> {
        self.face_neck_de
    }

    /// Apply to a linear Rec.2020 layer-input pixel using its cached N15 weight.
    #[must_use]
    pub fn apply(&self, pixel: [f32; 3], weight: f32) -> [f32; 3] {
        self.mapper.apply(pixel, weight, self.amount)
    }
}

fn mean_lab(
    mt: &Mt0,
    samples: &[ToneSample],
    total_alpha: f64,
    pixel: impl Fn(&ToneSample) -> [f32; 3],
) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for sample in samples.iter().filter(|s| s.alpha > 0.0) {
        for (sum, lab) in sum.iter_mut().zip(mt.mt1(pixel(sample))) {
            *sum += f64::from(sample.alpha) * lab;
        }
    }
    sum.map(|v| v / total_alpha)
}
