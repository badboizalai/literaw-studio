//! Spike S-P06-1 (T-P06-14): phần đo chung cho `report` và `blind`.
//! Dùng thẳng `CurveResolved`, Π và DRT của sản phẩm; chỉ thứ tự hợp thành là viết lại ở đây.

use std::error::Error;

use literaw_color::curvespace::{decode, encode};
use literaw_color::drt::DRT_V1;
use literaw_core::nodes::curve::{CurveConsts, CurveResolved, LUT_SIZE, lut_lookup};
use literaw_core::params::Curve;
use serde_json::{Value, json};

pub type Res<T> = Result<T, Box<dyn Error>>;

/// Thứ tự hợp thành, đọc từ phải sang trái (P parametric, G point RGB, F Fade, C point kênh).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// `C ∘ F ∘ G ∘ P` — đã chốt (Q-P06-05).
    Adopted,
    /// `F ∘ C ∘ G ∘ P`
    FadeLast,
    /// `F ∘ G ∘ C ∘ P`
    ChannelFirst,
    /// `C ∘ F ∘ P ∘ G`
    ParamAfterRgb,
}

impl Order {
    pub const ALL: [Self; 4] = [
        Self::Adopted,
        Self::FadeLast,
        Self::ChannelFirst,
        Self::ParamAfterRgb,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Adopted => "C∘F∘G∘P",
            Self::FadeLast => "F∘C∘G∘P",
            Self::ChannelFirst => "F∘G∘C∘P",
            Self::ParamAfterRgb => "C∘F∘P∘G",
        }
    }
}

#[must_use]
pub fn eval(r: &CurveResolved, order: Order, channel: usize, q: f64) -> f64 {
    let p = |v| r.parametric.eval(v);
    let g = |v| r.rgb.as_ref().map_or(v, |k| k.eval(v));
    let f = |v| r.fade_b + (1.0 - r.fade_b) * v;
    let c = |v| r.ch[channel].as_ref().map_or(v, |k| k.eval(v));
    match order {
        Order::Adopted => c(f(g(p(q)))),
        Order::FadeLast => f(c(g(p(q)))),
        Order::ChannelFirst => f(g(c(p(q)))),
        Order::ParamAfterRgb => c(f(p(g(q)))),
    }
}

/// Cùng bố cục với `CurveResolved::bake`.
#[must_use]
pub fn bake(r: &CurveResolved, order: Order) -> Vec<f32> {
    (0..3 * LUT_SIZE)
        .map(|i| {
            let q = (i % LUT_SIZE) as f64 / (LUT_SIZE - 1) as f64;
            eval(r, order, i / LUT_SIZE, q) as f32
        })
        .collect()
}

/// N09 trên một pixel scene-linear Rec.2020.
#[must_use]
pub fn apply(lut: &[f32], x: [f32; 3]) -> [f32; 3] {
    let (q, res) = encode(&DRT_V1, x);
    let q = std::array::from_fn(|c| lut_lookup(lut, c, q[c]));
    decode(&DRT_V1, q, res).0
}

#[must_use]
pub fn consts(lambda: f64, fade_k: f64) -> CurveConsts {
    CurveConsts { lambda, fade_k }
}

/// Các preset VN/CN có `curve`, đã đổi 0–255 → [0, 1] theo spec §7.
pub fn preset_curves() -> Res<Vec<(String, Value)>> {
    let mut out = Vec::new();
    for src in [
        include_str!("../../../docs/06-research/presets_vn.json"),
        include_str!("../../../docs/06-research/presets_cn.json"),
    ] {
        for p in serde_json::from_str::<Vec<Value>>(src)? {
            let Some(curve) = p["curve"].as_object() else {
                continue;
            };
            let mut unit = json!({});
            for (key, pts) in curve {
                let pts: Vec<[f64; 2]> = serde_json::from_value(pts.clone())?;
                let pts = pts
                    .iter()
                    .map(|p| p.map(|v| (v / 255.0 * 1e4).round() / 1e4));
                unit[key] = json!(pts.collect::<Vec<_>>());
            }
            out.push((p["id"].as_str().ok_or("preset thiếu id")?.to_owned(), unit));
        }
    }
    Ok(out)
}

/// Curve của preset cộng thêm các trường trong `overlay`.
pub fn with_overlay(base: &Value, overlay: &Value) -> Res<Curve> {
    let mut merged = base.clone();
    for (key, v) in overlay.as_object().ok_or("overlay phải là object")? {
        merged[key] = v.clone();
    }
    Ok(serde_json::from_value(merged)?)
}

/// Hoán vị của A/B/C, tất định theo (seed, trial).
#[must_use]
pub fn shuffle3(seed: u64, trial: u64) -> [usize; 3] {
    const PERMS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    // splitmix64
    let mut z = seed.wrapping_add((trial + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    PERMS[((z ^ (z >> 31)) % 6) as usize]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]

    use super::*;
    use literaw_core::nodes::curve::CURVE_CONSTS;

    fn resolved(base: &Value, overlay: &Value) -> CurveResolved {
        let c = with_overlay(base, overlay).expect("curve");
        CurveResolved::from_params(&c, &CURVE_CONSTS)
    }

    // Thứ tự "đã chốt" phải là đúng mã sản phẩm, nếu không mọi số so sánh đều vô nghĩa.
    #[test]
    fn adopted_order_is_the_product_bake() {
        let all = json!({
            "b": [[0.0, 0.0], [0.25, 0.32], [1.0, 0.92]],
            "lift_blacks": 50,
            "parametric": {"shadows": 60, "highlights": -60}
        });
        let presets = preset_curves().expect("presets");
        assert!(presets.len() >= 18, "{}", presets.len());
        for (id, base) in &presets {
            let r = resolved(base, &all);
            assert_eq!(bake(&r, Order::Adopted), r.bake().to_vec(), "{id}");
        }
    }

    // Curve kênh neo (0,0): chỉ thứ tự đã chốt nhuộm được điểm đen do Fade nâng.
    #[test]
    fn channel_after_fade_tints_lifted_black() {
        let r = resolved(
            &json!({}),
            &json!({"b": [[0.0, 0.0], [0.25, 0.32], [1.0, 1.0]], "lift_blacks": 50}),
        );
        let black = |o| [0, 1, 2].map(|c| eval(&r, o, c, 0.0));
        let [red, green, blue] = black(Order::Adopted);
        assert_eq!(red, green);
        assert!(blue > red + 0.01);
        let [red, green, blue] = black(Order::FadeLast);
        assert_eq!((red, green), (green, blue));
    }

    #[test]
    fn shuffle_is_deterministic_and_covers_all_orders() {
        assert_eq!(shuffle3(1, 2), shuffle3(1, 2));
        let seen: std::collections::HashSet<_> = (0..200).map(|t| shuffle3(7, t)).collect();
        assert_eq!(seen.len(), 6);
    }
}
