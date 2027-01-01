//! N04N denoise (SPEC-P09) — khung kiểu theo contract `detail_types.rs` (DEC-012).
//! Tham chiếu CPU theo level pyramid + `DenoiseBackend` (plan §2.6, §2.8).

pub mod atrous;
pub mod noise_model;

use rayon::prelude::*;

use crate::nodes::demosaic::DemosaicAlgo;
use crate::ops::pyramid::Plane;
use crate::params::{Denoise, DenoiseMode};
use atrous::{from_opp, shrink, smooth, to_opp};

pub const DENOISE_IMPL: &str = "dn-v1.3";

pub struct DenoiseConsts;
impl DenoiseConsts {
    /// Số thang của Y tại L0.
    pub const SCALES: usize = 4;
    /// Số thang của C₁, C₂ tại L0: demosaic dồn nhiễu sắc độ về thang thô (CHG-0055).
    pub const SCALES_C: usize = 6;
    pub const B3: [f32; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];
    /// std nhiễu trắng đơn vị qua à trous B3 2D, thang 1..6.
    pub const ETA: [f32; 6] = [0.889, 0.200, 0.086, 0.041, 0.0204, 0.0102];
    pub const K_Y: f32 = 3.0; // tạm (S-P09-1)
    pub const K_C: f32 = 5.0; // tạm (CHG-0047)
    pub const G_LUMA: [f32; 4] = [1.0, 0.8, 0.5, 0.25];
    /// HQ, Markesteijn và ảnh không qua demosaic (CHG-0055).
    pub const H_CHROMA: [f32; 6] = [1.0, 1.5, 2.0, 2.5, 2.5, 2.5];
    /// RCD để lại nhiều nhiễu sắc độ hơn ở thang 2–4 (CHG-0055).
    pub const H_CHROMA_RCD: [f32; 6] = [1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
    pub const R_DETAIL_MAX: f32 = 0.5;
    /// tổng bán kính 2+4+8+16+32+64 = 126 (khớp SPEC-P02 N04N halo_px_at_l0)
    pub const HALO_PX: u32 = 126;
    /// std ×0,5 mỗi mức pyramid (xác nhận bằng test)
    pub const LEVEL_NOISE_FACTOR: f32 = 0.5;
    // ước lượng
    pub const EST_BINS: usize = 32;
    pub const EST_MIN_SAMPLES: usize = 500;
    pub const EST_MIN_BINS: usize = 4;
    pub const EST_CLIP_FRAC: f32 = 0.95;
    pub const Q25_HALF_NORMAL: f32 = 0.3186;
}

/// σ_c²(μ) = a_c μ + b_c (đơn vị chuẩn hóa sau N01). Cache theo (source hash, DENOISE_IMPL).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoiseModel {
    pub a: [f32; 3],
    pub b: [f32; 3],
    /// d_c (ColorData::wb_as_shot từ cam_mul P01, chuẩn hóa d_G = 1)
    pub wb: [f32; 3],
    pub valid_bins: [u8; 3],
    pub fallback: bool,
    pub impl_version: String,
}

/// Tham số N04N đã giải cho một mức pyramid.
#[derive(Clone, Debug, PartialEq)]
pub struct DenoiseResolved {
    /// 3·luma/100
    pub k_y: f32,
    /// 5·chroma/100
    pub k_c: f32,
    /// 0,5·`luma_detail`/100
    pub retain: f32,
    /// Hệ số ngưỡng sắc độ theo thang L0, chọn theo demosaic.
    pub h_chroma: [f32; 6],
    pub level: u32,
    /// Mô hình nhiễu tại L0.
    pub model: NoiseModel,
}

impl DenoiseResolved {
    /// `demosaic`: thuật toán N04 đã chạy; `None` = nguồn RGB hoặc chưa qua demosaic.
    #[must_use]
    pub fn from_params(
        p: &Denoise,
        level: u32,
        model: NoiseModel,
        demosaic: Option<DemosaicAlgo>,
    ) -> Self {
        Self {
            k_y: DenoiseConsts::K_Y * f32::from(p.luma) / 100.0,
            k_c: DenoiseConsts::K_C * f32::from(p.chroma) / 100.0,
            retain: DenoiseConsts::R_DETAIL_MAX * f32::from(p.luma_detail) / 100.0,
            h_chroma: if demosaic == Some(DemosaicAlgo::Rcd) {
                DenoiseConsts::H_CHROMA_RCD
            } else {
                DenoiseConsts::H_CHROMA
            },
            level,
            model,
        }
    }

    /// Uniform của một pass GPU (`g`, `h` đã dịch theo level).
    #[must_use]
    pub fn gpu_params(&self, scale: u32, dilation: u32) -> DenoiseParamsGpu {
        let level = self.level as usize;
        let at = |t: &[f32], j: usize| t.get(j.saturating_add(level)).copied().unwrap_or(0.0);
        let pad = |[x, y, z]: [f32; 3]| [x, y, z, 0.0];
        DenoiseParamsGpu {
            a: pad(self.model.a),
            b: pad(self.model.b),
            wb: pad(self.model.wb),
            g_luma: std::array::from_fn(|j| at(&DenoiseConsts::G_LUMA, j)),
            h_chroma: std::array::from_fn(|j| at(&self.h_chroma, j)),
            k_y: self.k_y,
            k_c: self.k_c,
            retain: self.retain,
            level_noise: self.level_noise(),
            scale,
            dilation,
            h_chroma_coarse: std::array::from_fn(|j| at(&self.h_chroma, j + 4)),
        }
    }

    fn level_noise(&self) -> f32 {
        DenoiseConsts::LEVEL_NOISE_FACTOR.powi(i32::try_from(self.level).unwrap_or(i32::MAX))
    }

    /// `luma = chroma = 0` ⇒ N04N skipped (REQ-P09-04).
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.k_y == 0.0 && self.k_c == 0.0
    }

    /// Khử nhiễu ảnh camera RGB ở mức `level` tại chỗ. Kích thước không khớp ⇒ giữ nguyên.
    #[allow(clippy::many_single_char_names)] // w, h, d, r, g, b: ký hiệu theo plan §2.3
    pub fn apply_cpu(&self, img: &mut [[f32; 3]], w: u32, h: u32) {
        let (w, h) = (w as usize, h as usize);
        if self.is_identity() || img.len() != w * h {
            return;
        }
        let level = self.level as usize;
        // Y, C1, C2.
        let scales = [
            DenoiseConsts::SCALES,
            DenoiseConsts::SCALES_C,
            DenoiseConsts::SCALES_C,
        ]
        .map(|n| n.saturating_sub(level).max(1));
        let d = self
            .model
            .wb
            .map(|d| if d.is_finite() && d > 0.0 { d } else { 1.0 });
        // Cần 2 thang mịn để có c₂ (trung bình cục bộ cho σ(μ)); chỉ giữ 3 mặt phẳng c₂ thay vì
        // toàn bộ 19 mặt phẳng chi tiết để giảm đỉnh RAM ~5× trên ảnh lớn.
        let c2: [Plane; 3] = std::array::from_fn(|c| {
            let data: Vec<f32> = img.par_iter().map(|&x| to_opp(x, d)[c]).collect();
            let c1 = smooth(&Plane { w, h, data }, 1);
            smooth(&c1, 2)
        });
        let noise = self.level_noise();
        // σ của Y, C1, C2 tại mỗi pixel.
        let sigma: Vec<[f32; 3]> = (0..w * h)
            .into_par_iter()
            .map(|i| {
                let mu = from_opp([c2[0].data[i], c2[1].data[i], c2[2].data[i]], d);
                let [r, g, b]: [f32; 3] = std::array::from_fn(|c| {
                    let var = self.model.a[c] * mu[c].max(0.0) + self.model.b[c];
                    d[c] * d[c] * var.max(0.0) // NaN ⇒ 0
                });
                [
                    (r + g + b) / 3.0,
                    f32::midpoint(r, b),
                    (r + 4.0 * g + b) / 6.0,
                ]
                .map(|v| v.sqrt() * noise)
            })
            .collect();
        drop(c2);
        // Chỉ tích lũy phần bị co theo từng kênh đang bật (k > 0) rồi cộng vào đầu vào.
        let mut delta = vec![[0.0_f32; 3]; w * h];
        for (c, &n_scales) in scales.iter().enumerate() {
            let (k, gains, retain): (f32, &[f32], f32) = if c == 0 {
                (self.k_y, &DenoiseConsts::G_LUMA, self.retain)
            } else {
                (self.k_c, &self.h_chroma, 0.0)
            };
            if k == 0.0 {
                continue;
            }
            let data: Vec<f32> = img.par_iter().map(|&x| to_opp(x, d)[c]).collect();
            let mut cur = Plane { w, h, data };
            for j in 0..n_scales {
                // Thang j ở mức L ứng với thang j + L ở L0; vượt thang cuối ⇒ không co.
                let Some(&gain) = gains.get(j.saturating_add(level)) else {
                    break;
                };
                let next = smooth(&cur, 1 << j);
                let kt = k * gain * DenoiseConsts::ETA[j];
                delta
                    .par_iter_mut()
                    .zip(cur.data.par_iter().zip(&next.data))
                    .zip(&sigma)
                    .for_each(|((out, (&a, &b)), s)| {
                        let v = a - b;
                        out[c] += shrink(v, kt * s[c], retain) - v;
                    });
                cur = next;
            }
        }
        img.par_iter_mut().zip(&delta).for_each(|(x, &delta)| {
            let add = from_opp(delta, d);
            for (v, add) in x.iter_mut().zip(add) {
                *v = if v.is_finite() { *v } else { 0.0 } + add;
            }
        });
    }
}

/// Backend AI chưa có model hoặc không chạy được.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("AI denoise backend unavailable")]
pub struct AiUnavailable;

/// Backend khử nhiễu thay cho classic (AI: M-spec).
pub trait DenoiseBackend {
    /// # Errors
    /// Trả [`AiUnavailable`] khi không chạy được; `img` khi đó bị bỏ.
    fn run(
        &self,
        resolved: &DenoiseResolved,
        ai_strength: i16,
        img: &mut [[f32; 3]],
        w: u32,
        h: u32,
    ) -> Result<(), AiUnavailable>;
}

/// Cờ để `literaw-app` phát `dev://degraded` một lần/session (REQ-P09-12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DenoiseFallback {
    AiUnavailable,
}

/// Chạy N04N theo `mode`; `ai` thiếu hoặc lỗi ⇒ classic cùng `luma/chroma` và trả cờ fallback.
pub fn run_denoise(
    mode: DenoiseMode,
    ai: Option<&dyn DenoiseBackend>,
    resolved: &DenoiseResolved,
    ai_strength: i16,
    img: &mut [[f32; 3]],
    w: u32,
    h: u32,
) -> Option<DenoiseFallback> {
    let mut fallback = None;
    if mode == DenoiseMode::Ai {
        if let Some(ai) = ai {
            // Bản sao: backend lỗi giữa chừng không được làm bẩn đầu vào của classic.
            let mut out = img.to_vec();
            if ai.run(resolved, ai_strength, &mut out, w, h).is_ok() {
                img.copy_from_slice(&out);
                return None;
            }
        }
        fallback = Some(DenoiseFallback::AiUnavailable);
    }
    resolved.apply_cpu(img, w, h);
    fallback
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DenoiseParamsGpu {
    pub a: [f32; 4],               // 0   (rgb, _)
    pub b: [f32; 4],               // 16
    pub wb: [f32; 4],              // 32
    pub g_luma: [f32; 4],          // 48  (đã dịch theo level)
    pub h_chroma: [f32; 4],        // 64
    pub k_y: f32,                  // 80
    pub k_c: f32,                  // 84
    pub retain: f32,               // 88
    pub level_noise: f32,          // 92  (0,5^L)
    pub scale: u32,                // 96  thang đang xử lý (1..6)
    pub dilation: u32,             // 100
    pub h_chroma_coarse: [f32; 2], // 104 thang 5, 6 (đã dịch theo level)
}
const _: () = assert!(core::mem::size_of::<DenoiseParamsGpu>() == 112);

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    // TC-UNIT-DET-005: layout Rust khớp uniform WGSL (crates/literaw-gpu/tests/detail_layout.rs).
    #[test]
    fn denoise_params_gpu_layout() {
        assert_eq!(core::mem::size_of::<DenoiseParamsGpu>(), 112);
        assert_eq!(offset_of!(DenoiseParamsGpu, a), 0);
        assert_eq!(offset_of!(DenoiseParamsGpu, b), 16);
        assert_eq!(offset_of!(DenoiseParamsGpu, wb), 32);
        assert_eq!(offset_of!(DenoiseParamsGpu, g_luma), 48);
        assert_eq!(offset_of!(DenoiseParamsGpu, h_chroma), 64);
        assert_eq!(offset_of!(DenoiseParamsGpu, k_y), 80);
        assert_eq!(offset_of!(DenoiseParamsGpu, k_c), 84);
        assert_eq!(offset_of!(DenoiseParamsGpu, retain), 88);
        assert_eq!(offset_of!(DenoiseParamsGpu, level_noise), 92);
        assert_eq!(offset_of!(DenoiseParamsGpu, scale), 96);
        assert_eq!(offset_of!(DenoiseParamsGpu, dilation), 100);
        assert_eq!(offset_of!(DenoiseParamsGpu, h_chroma_coarse), 104);
    }

    // TC-UNIT-DET-005: NoiseModel tuần tự hóa khớp schema contract noise_model.schema.json.
    #[test]
    fn noise_model_matches_schema_contract() {
        let schema: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../specs/features/SPEC-P09-detail-sharpen-denoise/contracts/noise_model.schema.json"
        ))
        .expect("schema json");
        let validator = jsonschema::validator_for(&schema).expect("schema compile");
        let m = NoiseModel {
            a: [0.1, 0.1, 0.1],
            b: [0.001, 0.001, 0.001],
            wb: [2.0, 1.0, 1.5],
            valid_bins: [32, 30, 31],
            fallback: false,
            impl_version: DENOISE_IMPL.to_string(),
        };
        let v = serde_json::to_value(&m).expect("to json");
        assert!(validator.is_valid(&v), "NoiseModel không khớp schema: {v}");
        // Trường lạ phải bị schema từ chối (additionalProperties: false).
        let mut bad = v.clone();
        bad["extra"] = serde_json::json!(1);
        assert!(!validator.is_valid(&bad));
    }
}
