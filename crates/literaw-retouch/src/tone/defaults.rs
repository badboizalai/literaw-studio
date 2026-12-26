//! Automatic layers per retouch level and context profile (REQ-R03-13, spec §6.1).

use super::{ApplyTo, SkinEvenParams, SkinRednessParams, SkinToneParams, TonePreset};

/// Layers to create for one face; `None` = no layer of that type.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelLayers {
    /// `skin_redness`.
    pub redness: Option<SkinRednessParams>,
    /// `skin_even`.
    pub even: Option<SkinEvenParams>,
    /// `skin_tone`, only for an explicitly chosen tone.
    pub tone: Option<SkinToneParams>,
}

/// Defaults for `level` under context `context_id`. `tone` is the user's explicit
/// choice; absent or `keep` creates no tone layer.
#[must_use]
pub fn level_defaults(
    level: u8,
    context_id: Option<&str>,
    tone: Option<TonePreset>,
) -> LevelLayers {
    let (redness, even) = match level {
        2 => (20, 30),
        3 => (40, 50),
        _ => return LevelLayers::default(),
    };
    if context_id == Some("newborn") {
        return LevelLayers::default();
    }
    let even_cap = match context_id {
        Some("elderly" | "mens") => 30,
        _ => 100,
    };
    LevelLayers {
        redness: Some(SkinRednessParams {
            amount: redness,
            keep_flush: 40,
        }),
        even: Some(SkinEvenParams {
            amount: even.min(even_cap),
            keep_flush: 40,
            body_match: 0,
        }),
        tone: tone
            .filter(|&p| p != TonePreset::Keep && context_id != Some("corporate"))
            .map(|preset| SkinToneParams {
                preset,
                amount: 40,
                apply_to: ApplyTo::AllSkin,
            }),
    }
}
