//! N04N denoise (SPEC-P09) — khung kiểu theo contract `detail_types.rs` (DEC-012).
//! Thuật toán à trous / ước lượng nhiễu nằm ở các task sau (T-P09-02, T-P09-03).

pub mod atrous;
pub mod noise_model;

pub const DENOISE_IMPL: &str = "dn-v1.0";

pub struct DenoiseConsts;
impl DenoiseConsts {
    pub const SCALES: usize = 4;
    pub const B3: [f32; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];
    /// std nhiễu trắng đơn vị qua à trous B3 2D, thang 1..4.
    pub const ETA: [f32; 4] = [0.889, 0.200, 0.086, 0.041];
    pub const K_Y: f32 = 3.0; // tạm (S-P09-1)
    pub const K_C: f32 = 4.0; // tạm
    pub const G_LUMA: [f32; 4] = [1.0, 0.8, 0.5, 0.25];
    pub const H_CHROMA: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
    pub const R_DETAIL_MAX: f32 = 0.5;
    /// tổng bán kính 2+4+8+16 = 30 (khớp SPEC-P02 N04N halo_px_at_l0)
    pub const HALO_PX: u32 = 30;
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

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DenoiseParamsGpu {
    pub a: [f32; 4],        // 0   (rgb, _)
    pub b: [f32; 4],        // 16
    pub wb: [f32; 4],       // 32
    pub g_luma: [f32; 4],   // 48  (đã dịch theo level)
    pub h_chroma: [f32; 4], // 64
    pub k_y: f32,           // 80
    pub k_c: f32,           // 84
    pub retain: f32,        // 88
    pub level_noise: f32,   // 92  (0,5^L)
    pub scale: u32,         // 96  thang đang xử lý (1..4)
    pub dilation: u32,      // 100
    // Tên khớp contract/WGSL (`_pad`), không đổi để giữ layout.
    #[allow(clippy::pub_underscore_fields)]
    pub _pad: [u32; 2], // 104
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
        assert_eq!(offset_of!(DenoiseParamsGpu, _pad), 104);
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
