//! Spike S-P07-1 (T-P07-15): phần dùng chung cho `report` và `blind`.
//! Dùng thẳng `BandCenters`, `band_weights`, `chroma_gate`, `GradingResolved` của sản phẩm;
//! chỉ nhân bản `hsl_apply` để cho phép thay `HslConsts` (khóa trùng bit với bản sản phẩm qua test).

use std::error::Error;

use literaw_color::measure::Mt0;
use literaw_color::oklab::{OklabWork, lch_from_lab};
use literaw_color::primaries::Vec3;
use literaw_core::nodes::grading::GradingResolved;
use literaw_core::nodes::grading::masks::GradingConsts;
use literaw_core::nodes::hsl::HslResolved;
use literaw_core::nodes::hsl::bands::{BandCenters, HslConsts, band_weights, chroma_gate};
use literaw_core::params::{Grading, Hsl};
use serde_json::{Map, Value};

pub type Res<T> = Result<T, Box<dyn Error>>;

/// Một preset VN/CN đã tách phần HSL (N11) và Color Grading (N12).
#[derive(Debug, Clone)]
pub struct PresetRecipe {
    pub id: String,
    pub name: String,
    pub hsl: Hsl,
    pub grading: Grading,
    pub has_hsl: bool,
    pub has_grading: bool,
}

/// Δh (độ) chưa nhân gate với `HslConsts` tùy biến.
#[must_use]
pub fn hue_shift_with(
    centers: &BandCenters,
    sliders: &[f64; 8],
    hue_deg: f64,
    k: &HslConsts,
) -> f64 {
    let weights = band_weights(centers, hue_deg);
    (0..8)
        .map(|band| {
            let gap = if sliders[band] >= 0.0 {
                centers.gap_pos[band]
            } else {
                centers.gap_neg[band]
            };
            weights[band] * sliders[band] / 100.0 * k.hue_frac * gap
        })
        .sum()
}

/// HSL 8 dải với `HslConsts` tùy biến; khi `k == HSL_CONSTS` phải trùng từng bit với `hsl_apply`.
#[must_use]
pub fn hsl_apply_with(
    work: &OklabWork,
    centers: &BandCenters,
    p: &HslResolved,
    k: &HslConsts,
    rgb: Vec3,
) -> Vec3 {
    let lab = work.from_work(rgb);
    let [l, c, h] = lch_from_lab(lab);
    let gate = chroma_gate(k, c);
    if gate == 0.0 {
        return rgb;
    }
    let hue = h.to_degrees();
    let weights = band_weights(centers, hue);
    let mix = |v: &[f64; 8]| gate * weights.iter().zip(v).map(|(w, v)| w * v).sum::<f64>() / 100.0;
    let (sin, cos) = (hue + gate * hue_shift_with(centers, &p.h, hue, k))
        .to_radians()
        .sin_cos();
    let chroma = c * (1.0 + mix(&p.s)).max(0.0);
    let gain = (k.lum_ev * mix(&p.l)).exp2();
    work.to_work([l, chroma * cos, chroma * sin])
        .map(|v| v * gain)
}

/// Chạy N11 (HSL) → N12 (Color Grading) trên một pixel scene-linear Rec.2020.
#[must_use]
pub fn apply_stack(
    work: &OklabWork,
    centers: &BandCenters,
    hsl: &HslResolved,
    hk: &HslConsts,
    grading: &GradingResolved,
    gk: &GradingConsts,
    rgb: [f32; 3],
) -> [f32; 3] {
    let mut x = rgb.map(f64::from);
    if !hsl.is_identity() {
        x = hsl_apply_with(work, centers, hsl, hk, x);
    }
    if !grading.is_identity() {
        x = grading.apply(work, gk, x);
    }
    x.map(|v| v as f32)
}

/// Đọc đủ 31 preset từ `presets_vn.json` (21) và `presets_cn.json` (10),
/// ánh xạ `grading.midtones` → `grading.mids` theo SPEC-P07 §7.
pub fn presets() -> Res<Vec<PresetRecipe>> {
    let mut out = Vec::new();
    for src in [
        include_str!("../../../docs/06-research/presets_vn.json"),
        include_str!("../../../docs/06-research/presets_cn.json"),
    ] {
        for p in serde_json::from_str::<Vec<Value>>(src)? {
            let id = p["id"].as_str().ok_or("preset thiếu id")?.to_owned();
            let name = p["name_vi"]
                .as_str()
                .or_else(|| p["name"].as_str())
                .unwrap_or(&id)
                .to_owned();
            let hsl: Hsl = match p.get("hsl") {
                Some(v) if v.is_object() => serde_json::from_value(v.clone())?,
                _ => Hsl::default(),
            };
            let grading: Grading = match p.get("grading") {
                Some(Value::Object(map)) => {
                    let mut norm = Map::new();
                    for (k, v) in map {
                        let key = if k == "midtones" { "mids" } else { k.as_str() };
                        norm.insert(key.to_owned(), v.clone());
                    }
                    serde_json::from_value(Value::Object(norm))?
                }
                _ => Grading::default(),
            };
            let has_hsl = !HslResolved::from_params(&hsl, 0, 0).is_identity();
            let has_grading = !GradingResolved::from_params(&grading).is_identity();
            out.push(PresetRecipe {
                id,
                name,
                hsl,
                grading,
                has_hsl,
                has_grading,
            });
        }
    }
    Ok(out)
}

/// Đạo hàm nhỏ nhất của ánh xạ `h ↦ h + Δh` trên trường hợp xen kẽ xấu nhất (±100).
/// Cổng REQ-P07-05: ≥ 0,05.
#[must_use]
pub fn hue_min_slope(centers: &BandCenters, hue_frac: f64) -> f64 {
    let k = HslConsts {
        hue_frac,
        lum_ev: 1.0,
        gate_lo: 0.01,
        gate_hi: 0.04,
    };
    let mut worst = f64::INFINITY;
    // Trường hợp xấu nhất trên [c_j, c_{j+1}] là D_j = +100 và D_{j+1} = -100 (hoặc ngược lại).
    for pattern in [
        [100.0, -100.0, 100.0, -100.0, 100.0, -100.0, 100.0, -100.0],
        [-100.0, 100.0, -100.0, 100.0, -100.0, 100.0, -100.0, 100.0],
    ] {
        let map = |h: f64| h + hue_shift_with(centers, &pattern, h, &k);
        let mut prev = map(0.0);
        for i in 1..=7200 {
            let next = map(f64::from(i) * 0.05);
            worst = worst.min((next - prev) / 0.05);
            prev = next;
        }
    }
    worst
}

/// Độ dốc log-log nhỏ nhất của ramp xám `2⁻¹²…2⁸` qua N12 tại 8 góc `l_z ∈ {−100, +100}`,
/// `blending = 0` và lưới `balance ∈ {−100, −50, 0, 50, 100}` (cổng REQ-P07-14: ≥ 0,25).
#[must_use]
pub fn grading_min_log_slope(gk: &GradingConsts, work: &OklabWork) -> f64 {
    let mut worst = f64::INFINITY;
    for corner in 0..8 {
        let l = [1, 2, 4].map(|bit| if corner & bit == 0 { -100 } else { 100 });
        for balance in [-100, -50, 0, 50, 100] {
            let mut g = Grading {
                blending: 0,
                balance,
                ..Grading::default()
            };
            g.shadows.l = l[0];
            g.mids.l = l[1];
            g.highlights.l = l[2];
            let resolved = GradingResolved::from_params(&g);
            let luma = |step: i32| {
                let x = (f64::from(step) / 32.0).exp2();
                let [r, gr, b] = resolved.apply(work, gk, [x; 3]);
                (0.2627 * r + 0.6780 * gr + 0.0593 * b).log2()
            };
            let mut prev = luma(-12 * 32);
            for step in -12 * 32 + 1..=8 * 32 {
                let next = luma(step);
                worst = worst.min((next - prev) * 32.0);
                prev = next;
            }
        }
    }
    worst
}

/// Bước ΔL* kề lớn nhất trên ramp xám 16-bit (65536 mức, `2⁻¹²…2⁸` — khớp `TC-GOLD-CG-001`)
/// với `blending = 0`, `balance ∈ {−100, 0, 100}`, `l = ±100` xen kẽ (cổng banding ≤ 0,5).
#[must_use]
pub fn grading_banding_max_dl(gk: &GradingConsts, work: &OklabWork, mt: &Mt0) -> f64 {
    let mut max_dl = 0.0_f64;
    for balance in [-100, 0, 100] {
        for l in [[100, -100, 100], [-100, 100, -100]] {
            let mut g = Grading {
                blending: 0,
                balance,
                ..Grading::default()
            };
            g.shadows.l = l[0];
            g.mids.l = l[1];
            g.highlights.l = l[2];
            let resolved = GradingResolved::from_params(&g);
            let mut prev_l: Option<f64> = None;
            for i in 0..65_536u32 {
                let v = (20.0 * f64::from(i) / 65_535.0 - 12.0).exp2();
                let out = resolved.apply(work, gk, [v; 3]).map(|c| c as f32);
                let l_star = mt.mt1(out)[0];
                if let Some(p) = prev_l {
                    max_dl = max_dl.max((l_star - p).abs());
                }
                prev_l = Some(l_star);
            }
        }
    }
    max_dl
}

/// Hoán vị của A/B/C, tất định theo `(seed, trial)`.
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
    let mut z = seed.wrapping_add((trial + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    PERMS[((z ^ (z >> 31)) % 6) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use literaw_core::nodes::grading::masks::GRADING_CONSTS;
    use literaw_core::nodes::hsl::bands::HSL_CONSTS;
    use literaw_core::nodes::hsl::hsl_apply;

    // Khóa `hsl_apply_with` với `HSL_CONSTS` trùng từng bit với mã sản phẩm.
    #[test]
    fn product_hsl_matches_bit_for_bit() {
        let work = OklabWork::new().expect("oklab");
        let centers = BandCenters::compute();
        let samples = [
            [0.0, 0.0, 0.0],
            [0.18, 0.18, 0.18],
            [0.45, 0.28, 0.18],
            [0.12, 0.42, 0.14],
            [0.10, 0.22, 0.55],
            [0.85, 0.50, 0.35],
        ];
        for p in presets().expect("presets") {
            let r = HslResolved::from_params(&p.hsl, 0, 0);
            for rgb in samples {
                let a = hsl_apply(&work, &centers, &r, rgb);
                let b = hsl_apply_with(&work, &centers, &r, &HSL_CONSTS, rgb);
                assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits), "{}", p.id);
            }
        }
    }

    // Đọc đủ 31 preset (21 VN + 10 CN) và ánh xạ `midtones` → `mids`.
    #[test]
    fn loads_all_31_presets_and_maps_midtones() {
        let all = presets().expect("presets");
        assert_eq!(all.len(), 31);
        assert!(all.iter().filter(|p| p.has_hsl).count() >= 20);
        assert!(all.iter().filter(|p| p.has_grading).count() >= 20);
        let qing = all
            .iter()
            .find(|p| p.id == "cn-qingcheng-01")
            .expect("cn-qingcheng-01");
        assert_eq!(qing.grading.mids.h, 57);
    }

    // Cổng toán baseline: không gập hue (≥ 0,05) và đơn điệu ramp grading (≥ 0,25).
    #[test]
    fn baseline_gates_hold() {
        let centers = BandCenters::compute();
        let work = OklabWork::new().expect("oklab");
        assert!(hue_min_slope(&centers, HSL_CONSTS.hue_frac) >= 0.05);
        assert!(grading_min_log_slope(&GRADING_CONSTS, &work) >= 0.25);
        // Xác nhận tau_min = 0,10 cũ (trước CHG-0048) vi phạm cổng đơn điệu.
        let old = GradingConsts {
            tau_min: 0.10,
            ..GRADING_CONSTS
        };
        assert!(grading_min_log_slope(&old, &work) < 0.25);
    }

    #[test]
    fn shuffle_is_deterministic_and_covers_all_orders() {
        assert_eq!(shuffle3(1, 2), shuffle3(1, 2));
        let seen: std::collections::HashSet<_> = (0..200).map(|t| shuffle3(7, t)).collect();
        assert_eq!(seen.len(), 6);
    }
}
