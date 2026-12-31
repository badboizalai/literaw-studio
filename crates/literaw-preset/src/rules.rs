//! Preset class and group of every params leaf (contracts/amount-rules.md §1–§2, REQ-L01-03).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    JsonSchema,
    specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum PresetGroup {
    Tone,
    Color,
    Look,
    Detail,
    Effects,
    Wb,
    Retouch,
    Optics,
    CropAspect,
}

impl PresetGroup {
    /// Opt-in groups are not selected by default when applying (REQ-L01-09).
    #[must_use]
    pub fn opt_in(self) -> bool {
        matches!(
            self,
            Self::Wb | Self::Retouch | Self::Optics | Self::CropAspect
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresetClass {
    Yes,
    OptIn,
    Never,
}

/// Class and group of a leaf (JSON Pointer into `DevelopParams`). `Never` leaves have no group;
/// `None` = not classified (forbidden for schema leaves by TC-UNIT-PRESET-021).
#[must_use]
pub fn rule_of(path: &str) -> Option<(PresetClass, Option<PresetGroup>)> {
    use PresetGroup::{Color, CropAspect, Detail, Effects, Look, Optics, Tone, Wb};

    let segments: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
    let group = match segments.as_slice() {
        ["geometry", "crop", "x" | "y" | "w" | "h" | "angle"]
        | ["geometry", "rotate" | "flip_h"]
        | ["geometry", "perspective", _]
        | ["lens", "profile_id"]
        | ["demosaic" | "tone", "method"]
        | ["exposure", "hl_reconstruct"]
        | ["effects", "grain", "seed"]
        | ["ai", _, _]
        | ["masks"]
        | ["retouch", "layers"]
        | ["heal", "ops"] => return Some((PresetClass::Never, None)),
        ["exposure", "ev"]
        | [
            "tone",
            "highlights" | "shadows" | "whites" | "blacks" | "contrast",
        ]
        | ["curve", "rgb" | "r" | "g" | "b" | "lift_blacks"]
        | ["curve", "parametric", _]
        | ["presence", "texture" | "clarity" | "dehaze"] => Tone,
        ["profile", "id" | "intensity"]
        | ["hsl", _, _]
        | ["vibrance" | "saturation"]
        | ["grading", "blending" | "balance"]
        | ["grading", _, "h" | "s" | "l"]
        | ["presence", "skin_protect"] => Color,
        [
            "look",
            "lut_id" | "amount" | "film_sim" | "skin_protect" | "skin_protect_scope",
        ] => Look,
        ["sharpen", _]
        | [
            "denoise",
            "luma" | "luma_detail" | "chroma" | "mode" | "ai_strength",
        ] => Detail,
        ["effects", "grain" | "vignette" | "glow" | "halation", _] => Effects,
        ["wb", "mode" | "temp_k" | "tint"] => Wb,
        ["lens", "enable" | "ca" | "vignette" | "distortion"] => Optics,
        ["geometry", "crop", "aspect"] => CropAspect,
        _ => return None,
    };
    let class = if group.opt_in() {
        PresetClass::OptIn
    } else {
        PresetClass::Yes
    };
    Some((class, Some(group)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-FX-011
    #[test]
    fn effects_seed_has_no_preset_group() {
        assert_eq!(
            rule_of("/effects/grain/seed"),
            Some((PresetClass::Never, None))
        );
        for path in ["/effects/vignette/highlights", "/effects/glow/mode"] {
            assert_eq!(
                rule_of(path),
                Some((PresetClass::Yes, Some(PresetGroup::Effects)))
            );
        }
    }

    // TC-UNIT-FX-011
    #[test]
    fn preset_load_filters_seed_and_keeps_effect_controls() {
        use serde_json::{Value, json};

        let schema: Value = serde_json::from_str(&crate::preset_schema_json()).unwrap();
        let mut preset = schema["examples"][0].clone();
        preset["params"]["effects"] = json!({
            "grain": {"amount": 10, "seed": 42},
            "vignette": {"highlights": 40},
            "glow": {"mode": "orton"}
        });
        let loaded = crate::load_preset(&serde_json::to_vec(&preset).unwrap()).unwrap();
        assert_eq!(
            loaded.file.params["effects"],
            json!({
                "grain": {"amount": 10},
                "vignette": {"highlights": 40},
                "glow": {"mode": "orton"}
            })
        );
        assert!(
            loaded
                .report
                .ignored_paths
                .iter()
                .any(|path| path == "/effects/grain/seed")
        );
    }
}
