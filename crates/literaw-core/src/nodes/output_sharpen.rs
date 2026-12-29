//! SPEC-P12 T-P12-10 — N19 output sharpening (REQ-P12-13, REQ-P12-14, plan §2.4, DEC-020, DEC-037).
//!
//! USM trên kênh L (Oklab) trong không gian đầu ra, Gaussian tách được theo bảng `SHARPEN_SIGMA`
//! (điều chỉnh theo `dpi / 300` khi in `dpi > 300`), ngưỡng nhiễu mềm `t = 0,004`, giới hạn
//! overshoot 3×3 (`ΔL* ≤ 3`), và mask da M04 tùy chọn (`1 − 0,7·w_da`; vắng mask thì bỏ qua
//! `skin_protect`, không lỗi).
//!
//! Khai báo halo `⌈3σ⌉` cho `TilePlanner` qua [`TilePost::halo_px`], và cung cấp [`ExportResample`]
//! / [`apply_export_resize`] cho lần resample duy nhất của N17 (DEC-046).

use std::fmt;

use bytemuck::{Pod, Zeroable};
use literaw_ai::parsing::{MaskClass, MaskSet};
use literaw_color::icc::TargetKind;
use literaw_color::oklab::cbrt_signed;
use literaw_color::primaries::{
    ADOBE_RGB, DISPLAY_P3, Mat3, Primaries, REC2020, SRGB, mat_inv, mat_mul, mat_vec,
};
use literaw_color::transfer::Transfer;
use literaw_gpu::nodes::demosaic::wgpu;
use literaw_gpu::nodes::output_sharpen::{OutputSharpen, upload_skin_mask};
use rayon::prelude::*;

use crate::export::{PyrError, TilePost};
use crate::geom::GeomMap;
use crate::graph::exec_cpu::ExecError;
use crate::nodes::output::BitDepth;

pub const OUTPUT_SHARPEN_IMPL: &str = "osh-v1.0";

/// σ (px đầu ra) — REQ-P12-14, `contracts/export_types.rs`.
/// Hàng: Screen, Matte, Glossy; Cột: Low, Standard, High.
pub const SHARPEN_SIGMA: [[f32; 3]; 3] = [[0.5, 0.6, 0.7], [1.0, 1.2, 1.4], [0.8, 1.0, 1.2]];

/// Lực USM `k` cho Screen / Matte / Glossy × Low / Standard / High.
pub const SHARPEN_STRENGTH: [[f32; 3]; 3] =
    [[0.45, 0.75, 1.10], [0.60, 0.95, 1.35], [0.55, 0.85, 1.20]];

/// Ngưỡng nhiễu mềm trên kênh L Oklab (plan §2.4).
pub const NOISE_THRESHOLD: f32 = 0.004;

/// Giới hạn overshoot trên kênh L Oklab (`116 × 0,024 = 2,784 ΔL*`, đảm bảo `ΔL* ≤ 3` cả khi
/// cộng sai số lượng tử hóa 8-bit — REQ-P12-14, AC-P12-11).
pub const OVERSHOOT_LIMIT: f32 = 0.024;

/// Hệ số giảm lực vùng da (`1 − 0,7·w_da`, DEC-037 / REQ-P12-14).
pub const SKIN_PROTECT_FACTOR: f32 = 0.7;

/// Ottosson M1: linear sRGB (D65) → LMS.
const OKLAB_M1_SRGB: Mat3 = [
    [0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9],
    [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6],
    [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5],
];

/// Ottosson M2: LMS' → Oklab.
const OKLAB_M2: Mat3 = [
    [0.210_454_255_3, 0.793_617_785_0, -0.004_072_046_8],
    [1.977_998_495_1, -2.428_592_205_0, 0.450_593_709_9],
    [0.025_904_037_1, 0.782_771_766_2, -0.808_675_766_0],
];

/// Loại đích làm nét đầu ra (khớp `literaw_io::export::settings::SharpenFor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputSharpenFor {
    None,
    Screen,
    Matte,
    Glossy,
}

/// Mức làm nét đầu ra (khớp `literaw_io::export::settings::SharpenAmount`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputSharpenAmount {
    Low,
    Standard,
    High,
}

/// Cấu hình N19 (từ `ExportSettings.sharpen` và `ExportSettings.resize.dpi`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputSharpenConfig {
    pub for_: OutputSharpenFor,
    pub amount: OutputSharpenAmount,
    pub skin_protect: bool,
    pub dpi: u16,
}

impl Default for OutputSharpenConfig {
    fn default() -> Self {
        Self {
            for_: OutputSharpenFor::Screen,
            amount: OutputSharpenAmount::Standard,
            skin_protect: true,
            dpi: 300,
        }
    }
}

/// Bộ lọc resample đầu ra cho N17 (REQ-P12-13, DEC-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExportResample {
    Lanczos3,
    /// Tùy chọn nội bộ khi thu nhỏ > 8× (REQ-P12-13).
    Mitchell,
}

/// Chọn bộ lọc resample N17 theo tỉ lệ thu nhỏ: `Mitchell` khi thu nhỏ > 8×, ngược lại
/// `Lanczos3` (REQ-P12-13, DEC-046).
///
/// shortcut: N17 (`TileExporter`) chỉ có Lanczos-3, bán kính kẹp 12 px (đủ tới 4×), và
/// `ExportRender` chưa có trường `resample`; nối giá trị này khi N17 có Mitchell.
#[must_use]
pub fn choose_export_resample(src_size: (u32, u32), out_size: (u32, u32)) -> ExportResample {
    let sx = if out_size.0 > 0 {
        f64::from(src_size.0) / f64::from(out_size.0)
    } else {
        1.0
    };
    let sy = if out_size.1 > 0 {
        f64::from(src_size.1) / f64::from(out_size.1)
    } else {
        1.0
    };
    if sx.max(sy) > 8.0 {
        ExportResample::Mitchell
    } else {
        ExportResample::Lanczos3
    }
}

/// Cập nhật `GeomMap` với kích thước đầu ra `out_size` (tính bởi `output_size`, T-P12-03) để N17
/// gộp crop + resize trong một lần resample tuyến tính duy nhất (DEC-046), đồng thời trả bộ lọc
/// resample tương ứng ([`choose_export_resample`]).
#[must_use]
pub fn apply_export_resize(map: &GeomMap, out_size: (u32, u32)) -> (GeomMap, ExportResample) {
    let crop_w = if map.out_size.0 > 0 {
        f64::from(map.out_size.0) / map.out_scale.max(1e-9)
    } else {
        f64::from(map.src_size.0)
    };
    let crop_h = if map.out_size.1 > 0 {
        f64::from(map.out_size.1) / map.out_scale.max(1e-9)
    } else {
        f64::from(map.src_size.1)
    };
    let scale_x = if crop_w > 0.0 {
        f64::from(out_size.0) / crop_w
    } else {
        1.0
    };
    let scale_y = if crop_h > 0.0 {
        f64::from(out_size.1) / crop_h
    } else {
        1.0
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pre_resize = (
        crop_w.round().max(1.0) as u32,
        crop_h.round().max(1.0) as u32,
    );
    let resample = choose_export_resample(pre_resize, out_size);
    let resized = GeomMap {
        src_size: map.src_size,
        out_size,
        out_scale: scale_x.min(scale_y),
        lens: map.lens.clone(),
        orient: map.orient,
        h: map.h,
        h_inv: map.h_inv,
        crop: map.crop,
    };
    (resized, resample)
}

/// Mặt nạ trọng số da M04 trong không gian đầu ra (`w_da ∈ [0, 1]`).
/// Không in dữ liệu pixel trong `Debug` để giữ riêng tư (REQ-M04-18).
#[derive(Clone, PartialEq)]
pub struct SkinMask {
    width: u32,
    height: u32,
    weights: Vec<f32>,
}

impl fmt::Debug for SkinMask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SkinMask")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

impl SkinMask {
    /// Tạo mặt nạ từ vector trọng số `f32` (kẹp vào `[0, 1]`).
    ///
    /// # Errors
    /// Khi `width == 0`, `height == 0`, hoặc độ dài không khớp `width × height`.
    pub fn from_weights(width: u32, height: u32, mut weights: Vec<f32>) -> Result<Self, ExecError> {
        let expected = usize::try_from(u64::from(width) * u64::from(height))
            .map_err(|_| ExecError::Other("skin mask dimensions overflow".into()))?;
        if width == 0 || height == 0 || weights.len() != expected {
            return Err(ExecError::Other(format!(
                "skin mask length {} does not match {width}x{height}",
                weights.len()
            )));
        }
        for w in &mut weights {
            *w = if w.is_finite() {
                w.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        Ok(Self {
            width,
            height,
            weights,
        })
    }

    /// Tạo mặt nạ từ mảng `u8` (`0..=255` → `0.0..=1.0`).
    ///
    /// # Errors
    /// Khi kích thước bằng 0 hoặc độ dài không khớp `width × height`.
    pub fn from_u8(width: u32, height: u32, data: &[u8]) -> Result<Self, ExecError> {
        let weights = data.iter().map(|&v| f32::from(v) / 255.0).collect();
        Self::from_weights(width, height, weights)
    }

    /// Trích mặt nạ da từ `MaskSet` của M04 (`SkinAll`, fallback `FaceSkin`). Trả `None` nếu
    /// `MaskSet` chưa có lớp da (REQ-P12-14: vắng mask thì bỏ qua `skin_protect`, không lỗi).
    #[must_use]
    pub fn from_mask_set(masks: &MaskSet) -> Option<Self> {
        let plane = masks
            .plane(MaskClass::SkinAll, None)
            .or_else(|| masks.plane(MaskClass::FaceSkin, None))?;
        Self::from_u8(plane.w, plane.h, &plane.data).ok()
    }

    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    #[must_use]
    pub fn weights(&self) -> &[f32] {
        &self.weights
    }

    /// Lấy mẫu song tuyến tại tọa độ pixel toàn ảnh đầu ra `(gx, gy)` trong `full_w × full_h`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn sample_output(&self, gx: u32, gy: u32, full_w: u32, full_h: u32) -> f64 {
        if self.width == 0 || self.height == 0 || full_w == 0 || full_h == 0 {
            return 0.0;
        }
        let u = (f64::from(gx) + 0.5) / f64::from(full_w);
        let v = (f64::from(gy) + 0.5) / f64::from(full_h);
        let mx = (u * f64::from(self.width) - 0.5).clamp(0.0, f64::from(self.width - 1));
        let my = (v * f64::from(self.height) - 0.5).clamp(0.0, f64::from(self.height - 1));
        let x0 = mx.floor() as u32;
        let y0 = my.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = mx - f64::from(x0);
        let fy = my - f64::from(y0);
        let at = |x: u32, y: u32| f64::from(self.weights[(y * self.width + x) as usize]);
        let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * fx;
        let bot = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * fx;
        (top + (bot - top) * fy).clamp(0.0, 1.0)
    }
}

/// Uniform GPU N19 — `#[repr(C)]`, 160 byte (khớp `shaders/output/sharpen.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct OutputSharpenParamsGpu {
    pub target_to_lms: [[f32; 4]; 3],
    pub lms_to_target: [[f32; 4]; 3],
    pub sigma: f32,
    pub amount: f32,
    pub threshold: f32,
    pub overshoot: f32,
    pub skin_reduce: f32,
    pub gamma: f32,
    pub transfer: u32,
    pub radius_px: u32,
    pub has_skin_mask: u32,
    pub out_bits: u32,
    pub roi_origin_x: u32,
    pub roi_origin_y: u32,
    pub full_out_w: u32,
    pub full_out_h: u32,
    // Tên khớp WGSL (`_pad0`, `_pad1`).
    #[allow(clippy::pub_underscore_fields)]
    pub _pad0: u32,
    #[allow(clippy::pub_underscore_fields)]
    pub _pad1: u32,
}
const _: () = assert!(core::mem::size_of::<OutputSharpenParamsGpu>() == 160);

/// Tham số N19 đã giải quyết cho CPU tham chiếu f64 và uniform GPU.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputSharpenResolved {
    pub sigma: f32,
    pub amount: f32,
    pub threshold: f32,
    pub overshoot: f32,
    pub skin_reduce: f32,
    pub radius_px: u32,
    pub target: TargetKind,
}

fn target_primaries_and_transfer(target: TargetKind) -> (Primaries, Transfer, u32) {
    match target {
        TargetKind::Srgb | TargetKind::IccLut => (SRGB, Transfer::Srgb, 1),
        TargetKind::DisplayP3 => (DISPLAY_P3, Transfer::DISPLAY_P3, 1),
        TargetKind::AdobeRgbCompatible => (ADOBE_RGB, Transfer::AdobeRgb, 2),
        TargetKind::Rec2020 => (REC2020, Transfer::Rec2020, 3),
    }
}

fn oklab_matrices_for(target: TargetKind) -> (Mat3, Mat3, Mat3) {
    let (prim, _, _) = target_primaries_and_transfer(target);
    // D65 primaries của 4 đích đều khả nghịch; fallback M1 sRGB chỉ phòng thủ.
    let target_to_lms = if prim == SRGB {
        OKLAB_M1_SRGB
    } else if let (Ok(xyz_to_srgb), Ok(p_to_xyz)) = (SRGB.xyz_to_rgb(), prim.rgb_to_xyz()) {
        mat_mul(&OKLAB_M1_SRGB, &mat_mul(&xyz_to_srgb, &p_to_xyz))
    } else {
        OKLAB_M1_SRGB
    };
    let lms_to_target =
        mat_inv(&target_to_lms).unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    let m2_inv = mat_inv(&OKLAB_M2).unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    (target_to_lms, lms_to_target, m2_inv)
}

#[allow(clippy::cast_possible_truncation)]
fn to_gpu_mat3(m: &Mat3) -> [[f32; 4]; 3] {
    std::array::from_fn(|col| [m[0][col] as f32, m[1][col] as f32, m[2][col] as f32, 0.0])
}

fn smoothstep_f64(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl OutputSharpenResolved {
    /// Giải tham số từ `config` và đích màu `target`. Trả `None` khi `for_ == None` (tắt hoàn toàn).
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn resolve(config: OutputSharpenConfig, target: TargetKind) -> Option<Self> {
        let media_idx = match config.for_ {
            OutputSharpenFor::None => return None,
            OutputSharpenFor::Screen => 0,
            OutputSharpenFor::Matte => 1,
            OutputSharpenFor::Glossy => 2,
        };
        let amt_idx = match config.amount {
            OutputSharpenAmount::Low => 0,
            OutputSharpenAmount::Standard => 1,
            OutputSharpenAmount::High => 2,
        };
        let base_sigma = SHARPEN_SIGMA[media_idx][amt_idx];
        // Print media (Matte/Glossy) scale σ proportionally when DPI > 300 (REQ-P12-14, plan §2.4).
        let sigma = if matches!(
            config.for_,
            OutputSharpenFor::Matte | OutputSharpenFor::Glossy
        ) && config.dpi > 300
        {
            base_sigma * (f32::from(config.dpi) / 300.0)
        } else {
            base_sigma
        };
        let radius_px = (3.0 * sigma).ceil() as u32;
        Some(Self {
            sigma,
            amount: SHARPEN_STRENGTH[media_idx][amt_idx],
            threshold: NOISE_THRESHOLD,
            overshoot: OVERSHOOT_LIMIT,
            skin_reduce: if config.skin_protect {
                SKIN_PROTECT_FACTOR
            } else {
                0.0
            },
            radius_px,
            target,
        })
    }

    /// Halo `⌈3σ⌉` (px đầu ra) khai báo cho `TilePlanner`; bằng 0 khi tắt.
    #[must_use]
    pub fn halo_px(config: OutputSharpenConfig) -> u32 {
        Self::resolve(config, TargetKind::Srgb).map_or(0, |r| r.radius_px)
    }

    /// Dựng uniform GPU (160 byte) cho một tile tại `roi_origin` trong ảnh đầy đủ `full_out_size`.
    #[must_use]
    pub fn gpu_params(
        &self,
        out_bits: BitDepth,
        has_skin_mask: bool,
        roi_origin: [u32; 2],
        full_out_size: [u32; 2],
    ) -> OutputSharpenParamsGpu {
        let (target_to_lms, lms_to_target, _) = oklab_matrices_for(self.target);
        let (_, _, transfer) = target_primaries_and_transfer(self.target);
        let gamma = match self.target {
            TargetKind::AdobeRgbCompatible => 563.0 / 256.0,
            _ => 2.4,
        };
        OutputSharpenParamsGpu {
            target_to_lms: to_gpu_mat3(&target_to_lms),
            lms_to_target: to_gpu_mat3(&lms_to_target),
            sigma: self.sigma,
            amount: self.amount,
            threshold: self.threshold,
            overshoot: self.overshoot,
            skin_reduce: self.skin_reduce,
            gamma,
            transfer,
            radius_px: self.radius_px,
            has_skin_mask: u32::from(has_skin_mask && self.skin_reduce > 0.0),
            out_bits: out_bits as u32,
            roi_origin_x: roi_origin[0],
            roi_origin_y: roi_origin[1],
            full_out_w: full_out_size[0],
            full_out_h: full_out_size[1],
            _pad0: 0,
            _pad1: 0,
        }
    }

    /// Tham chiếu CPU f64 cho ảnh mã hóa `f32` trong `[0, 1]`. Khi `resolved == None`, giữ nguyên
    /// từng bit (REQ-P12-14).
    ///
    /// # Panics
    /// Khi `img.len() != w as usize * h as usize`.
    pub fn apply_cpu_f32(
        resolved: Option<&Self>,
        img: &mut [[f32; 3]],
        w: u32,
        h: u32,
        skin_mask: Option<&SkinMask>,
    ) {
        let Some(res) = resolved else {
            return;
        };
        let (wu, hu) = (w as usize, h as usize);
        assert_eq!(img.len(), wu * hu);
        if wu == 0 || hu == 0 {
            return;
        }
        let mut src64: Vec<[f64; 3]> = img
            .iter()
            .map(|p| p.map(|v| if v.is_finite() { f64::from(v) } else { 0.0 }))
            .collect();
        let changed = res.apply_cpu_f64_in_place(&mut src64, w, h, skin_mask);
        for ((dst, &val), &ch) in img.iter_mut().zip(&src64).zip(&changed) {
            if ch {
                #[allow(clippy::cast_possible_truncation)]
                {
                    *dst = val.map(|v| v.clamp(0.0, 1.0) as f32);
                }
            } else {
                *dst = dst.map(|v| if v.is_finite() { v } else { 0.0 });
            }
        }
    }

    /// Tham chiếu CPU f64 cho ảnh mã hóa 8-bit (`[u8; 3]`). Khi `resolved == None`, giữ nguyên từng
    /// byte.
    ///
    /// # Panics
    /// Khi `img.len() != w as usize * h as usize`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn apply_cpu_u8(
        resolved: Option<&Self>,
        img: &mut [[u8; 3]],
        w: u32,
        h: u32,
        skin_mask: Option<&SkinMask>,
    ) {
        let Some(res) = resolved else {
            return;
        };
        let (wu, hu) = (w as usize, h as usize);
        assert_eq!(img.len(), wu * hu);
        if wu == 0 || hu == 0 {
            return;
        }
        let mut buf: Vec<[f64; 3]> = img
            .iter()
            .map(|p| p.map(|v| f64::from(v) / 255.0))
            .collect();
        let changed = res.apply_cpu_f64_in_place(&mut buf, w, h, skin_mask);
        for ((dst, &val), &ch) in img.iter_mut().zip(&buf).zip(&changed) {
            if ch {
                *dst = val.map(|v| (v * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8);
            }
        }
    }

    /// Tham chiếu CPU f64 cho ảnh mã hóa 16-bit (`[u16; 3]`). Khi `resolved == None`, giữ nguyên
    /// từng giá trị.
    ///
    /// # Panics
    /// Khi `img.len() != w as usize * h as usize`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn apply_cpu_u16(
        resolved: Option<&Self>,
        img: &mut [[u16; 3]],
        w: u32,
        h: u32,
        skin_mask: Option<&SkinMask>,
    ) {
        let Some(res) = resolved else {
            return;
        };
        let (wu, hu) = (w as usize, h as usize);
        assert_eq!(img.len(), wu * hu);
        if wu == 0 || hu == 0 {
            return;
        }
        let mut buf: Vec<[f64; 3]> = img
            .iter()
            .map(|p| p.map(|v| f64::from(v) / 65535.0))
            .collect();
        let changed = res.apply_cpu_f64_in_place(&mut buf, w, h, skin_mask);
        for ((dst, &val), &ch) in img.iter_mut().zip(&buf).zip(&changed) {
            if ch {
                *dst = val.map(|v| (v * 65535.0 + 0.5).floor().clamp(0.0, 65535.0) as u16);
            }
        }
    }

    /// Lõi f64 chung cho các mức bit; trả cờ `changed` mỗi pixel để giữ nguyên pixel phẳng.
    #[allow(
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn apply_cpu_f64_in_place(
        &self,
        img: &mut [[f64; 3]],
        w: u32,
        h: u32,
        skin_mask: Option<&SkinMask>,
    ) -> Vec<bool> {
        let (wu, hu) = (w as usize, h as usize);
        let (_, transfer, _) = target_primaries_and_transfer(self.target);
        let (target_to_lms, lms_to_target, m2_inv) = oklab_matrices_for(self.target);

        // Pass 1: encoded target RGB → Oklab (L, a, b)
        let labs: Vec<[f64; 3]> = img
            .par_iter()
            .map(|&p| {
                let lin = p.map(|v| transfer.decode(v.clamp(0.0, 1.0)));
                let lms = mat_vec(&target_to_lms, lin);
                mat_vec(&OKLAB_M2, lms.map(cbrt_signed))
            })
            .collect();

        // 1D Gaussian kernel (normalized, radius = ceil(3σ))
        let r = self.radius_px as isize;
        let sigma = f64::from(self.sigma);
        let mut weights: Vec<f64> = (-r..=r)
            .map(|o| {
                let t = o as f64 / sigma;
                (-0.5 * t * t).exp()
            })
            .collect();
        let wsum: f64 = weights.iter().sum();
        for v in &mut weights {
            *v /= wsum;
        }

        // Pass 2: horizontal Gaussian on L (clamp-to-edge)
        let max_x = wu as isize - 1;
        let mut blur_h = vec![0.0_f64; wu * hu];
        blur_h
            .par_chunks_exact_mut(wu)
            .enumerate()
            .for_each(|(y, dst_row)| {
                let row = &labs[y * wu..(y + 1) * wu];
                for (x, out) in dst_row.iter_mut().enumerate() {
                    let xi = x as isize;
                    let mut acc = 0.0;
                    for (o, &kw) in (-r..=r).zip(&weights) {
                        let sx = (xi + o).clamp(0, max_x) as usize;
                        acc += kw * row[sx][0];
                    }
                    *out = acc;
                }
            });

        // Pass 3: vertical Gaussian + 3×3 overshoot clamp + soft noise threshold + skin mask
        let max_y = hu as isize - 1;
        let threshold = f64::from(self.threshold);
        let amount = f64::from(self.amount);
        let overshoot = f64::from(self.overshoot);
        let skin_reduce = f64::from(self.skin_reduce);
        let use_skin = skin_mask.filter(|_| skin_reduce > 0.0);

        let mut changed = vec![false; wu * hu];
        img.par_chunks_exact_mut(wu)
            .zip(changed.par_chunks_exact_mut(wu))
            .enumerate()
            .for_each(|(y, (dst_row, ch_row))| {
                let yi = y as isize;
                for x in 0..wu {
                    let xi = x as isize;
                    let lab = labs[y * wu + x];
                    let mut blur = 0.0;
                    for (o, &kw) in (-r..=r).zip(&weights) {
                        let sy = (yi + o).clamp(0, max_y) as usize;
                        blur += kw * blur_h[sy * wu + x];
                    }
                    let d = lab[0] - blur;
                    let gate = smoothstep_f64(0.5 * threshold, 1.5 * threshold, d.abs());
                    let d_eff = d * gate;
                    if d_eff.abs() <= 1e-7 {
                        continue;
                    }

                    let mut l_min = lab[0];
                    let mut l_max = lab[0];
                    for dy in -1..=1isize {
                        let sy = (yi + dy).clamp(0, max_y) as usize;
                        for dx in -1..=1isize {
                            let sx = (xi + dx).clamp(0, max_x) as usize;
                            let lv = labs[sy * wu + sx][0];
                            l_min = l_min.min(lv);
                            l_max = l_max.max(lv);
                        }
                    }

                    let lo_bound = (l_min - overshoot).max(0.0);
                    let hi_bound = (l_max + overshoot).min(1.0);
                    let full_l = (lab[0] + amount * d_eff).clamp(lo_bound, hi_bound);
                    let w_skin = use_skin.map_or(0.0, |m| {
                        #[allow(clippy::cast_possible_truncation)]
                        m.sample_output(x as u32, y as u32, w, h)
                    });
                    let skin_factor = 1.0 - skin_reduce * w_skin;
                    let l_out = (lab[0] + skin_factor * (full_l - lab[0])).clamp(0.0, 1.0);
                    if (l_out - lab[0]).abs() <= 1e-7 {
                        continue;
                    }

                    let lms_cbrt = mat_vec(&m2_inv, [l_out, lab[1], lab[2]]);
                    let lin = mat_vec(&lms_to_target, lms_cbrt.map(|v| v * v * v))
                        .map(|v| v.clamp(0.0, 1.0));
                    dst_row[x] = lin.map(|v| transfer.encode(v));
                    ch_row[x] = true;
                }
            });
        changed
    }
}

/// Hiện thực [`TilePost`] cho N19 để gắn trực tiếp vào `TileExporter` (`ExportRender.post`).
pub struct OutputSharpenTilePost {
    resolved: Option<OutputSharpenResolved>,
    gpu: Option<OutputSharpen>,
    skin_texture: Option<wgpu::Texture>,
    full_out_size: [u32; 2],
}

impl OutputSharpenTilePost {
    /// Tạo post-pass N19 cho một ảnh xuất cỡ `full_out_size`. Khi `config.for_ == None`, không
    /// biên dịch shader và [`TilePost::encode`] sao chép nguyên vẹn từng bit.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        config: OutputSharpenConfig,
        target: TargetKind,
        full_out_size: [u32; 2],
        skin_mask: Option<&SkinMask>,
    ) -> Self {
        let resolved = OutputSharpenResolved::resolve(config, target);
        let (gpu, skin_texture) = if let Some(res) = resolved {
            let gpu = OutputSharpen::new(device, queue);
            let skin_texture = skin_mask
                .filter(|_| res.skin_reduce > 0.0)
                .map(|m| upload_skin_mask(device, queue, m.width(), m.height(), m.weights()));
            (Some(gpu), skin_texture)
        } else {
            (None, None)
        };
        Self {
            resolved,
            gpu,
            skin_texture,
            full_out_size,
        }
    }
}

impl TilePost for OutputSharpenTilePost {
    fn halo_px(&self) -> u32 {
        self.resolved.map_or(0, |r| r.radius_px)
    }

    fn encode(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        origin: [u32; 2],
    ) -> Result<wgpu::Texture, PyrError> {
        let (Some(res), Some(gpu)) = (&self.resolved, &self.gpu) else {
            // Tắt hoàn toàn: sao chép nguyên vẹn từng bit từ đầu ra N18.
            let dst = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("output sharpen passthrough"),
                size: src.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: src.format(),
                usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            enc.copy_texture_to_texture(src.as_image_copy(), dst.as_image_copy(), src.size());
            return Ok(dst);
        };
        let bits = match src.format() {
            wgpu::TextureFormat::Rgba8Unorm => BitDepth::U8,
            wgpu::TextureFormat::Rgba16Uint => BitDepth::U16,
            wgpu::TextureFormat::Rgba32Float => BitDepth::F32,
            other => {
                return Err(PyrError::Render(format!(
                    "N19 unsupported texture format {other:?}"
                )));
            }
        };
        let params = res.gpu_params(
            bits,
            self.skin_texture.is_some(),
            origin,
            self.full_out_size,
        );
        gpu.encode(device, enc, src, self.skin_texture.as_ref(), &params)
            .map_err(|e| PyrError::Render(e.to_string()))
    }
}
