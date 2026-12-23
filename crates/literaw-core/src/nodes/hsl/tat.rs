//! SPEC-P07 T-P07-11 — phân bổ delta kéo TAT (REQ-P07-11, Q-P07-06): hàm thuần `hsl_tat_patch`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::params::Hsl;

/// Ngưỡng trọng số tối thiểu để một dải nhận delta (Q-P07-06).
const MIN_WEIGHT: f64 = 0.1;

/// Kênh TAT: hue, saturation, luminance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum HslChannel {
    H,
    S,
    L,
}

const BAND_NAMES: [&str; 8] = [
    "red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta",
];

/// JSON Merge Patch `{hsl:{<band>:{<channel>: v}}}` cho các dải có `w_k ≥ 0,1`;
/// `v = clamp(cur + round(d·w_k / max_j w_j), −100, 100)`. `max_j w_j < 0,1` ⇒ `{}`.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // clamped to [−100, 100] before the cast
pub fn hsl_tat_patch(weights: &[f64; 8], channel: HslChannel, delta: i16, current: &Hsl) -> Value {
    let max = weights.iter().copied().fold(0.0_f64, f64::max);
    if max < MIN_WEIGHT {
        return json!({});
    }
    let bands = [
        &current.red,
        &current.orange,
        &current.yellow,
        &current.green,
        &current.aqua,
        &current.blue,
        &current.purple,
        &current.magenta,
    ];
    let key = match channel {
        HslChannel::H => "h",
        HslChannel::S => "s",
        HslChannel::L => "l",
    };
    let mut hsl = Map::new();
    for (k, w) in weights.iter().enumerate() {
        if *w < MIN_WEIGHT {
            continue;
        }
        let cur = match channel {
            HslChannel::H => bands[k].h,
            HslChannel::S => bands[k].s,
            HslChannel::L => bands[k].l,
        };
        let step = (f64::from(delta) * w / max).round();
        let v = (f64::from(cur) + step).clamp(-100.0, 100.0) as i16;
        hsl.insert(BAND_NAMES[k].to_owned(), json!({ key: v }));
    }
    json!({ "hsl": hsl })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::HslBand;

    fn band(h: i16, s: i16, l: i16) -> HslBand {
        HslBand { h, s, l }
    }

    // TC-UNIT-HSL-004: phân bổ theo trọng số, ngưỡng 0,1, kẹp ±100, patch rỗng dưới ngưỡng.
    #[test]
    fn tat_distributes_delta_by_weight() {
        // TC-UNIT-HSL-004
        let mut w = [0.0; 8];
        w[0] = 0.3; // red
        w[1] = 1.0; // orange
        let patch = hsl_tat_patch(&w, HslChannel::S, 20, &Hsl::default());
        assert_eq!(
            patch,
            json!({"hsl": {"red": {"s": 6}, "orange": {"s": 20}}})
        );
    }

    #[test]
    fn tat_skips_weights_below_threshold_and_clamps() {
        // TC-UNIT-HSL-004
        let mut w = [0.0; 8];
        w[0] = 0.09; // dưới ngưỡng: không đổi
        w[1] = 1.0;
        w[2] = 0.1; // đúng ngưỡng: nhận delta
        let current = Hsl {
            orange: band(0, 95, 0),
            ..Hsl::default()
        };
        let patch = hsl_tat_patch(&w, HslChannel::S, 20, &current);
        assert_eq!(
            patch,
            json!({"hsl": {"orange": {"s": 100}, "yellow": {"s": 2}}})
        );
    }

    #[test]
    fn tat_below_threshold_is_empty_patch() {
        // TC-UNIT-HSL-004: biên xám max_j w_j < 0,1 ⇒ patch rỗng
        let w = [0.099; 8];
        assert_eq!(
            hsl_tat_patch(&w, HslChannel::L, 50, &Hsl::default()),
            json!({})
        );
    }

    #[test]
    fn tat_channel_selects_field() {
        // TC-UNIT-HSL-004
        let mut w = [0.0; 8];
        w[5] = 1.0; // blue
        let current = Hsl {
            blue: band(7, 0, -3),
            ..Hsl::default()
        };
        assert_eq!(
            hsl_tat_patch(&w, HslChannel::H, -10, &current),
            json!({"hsl": {"blue": {"h": -3}}})
        );
    }
}
