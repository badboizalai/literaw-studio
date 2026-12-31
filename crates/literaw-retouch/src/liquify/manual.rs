//! Liquify tay (`liquify_manual`): lưới `U_m`, dab Push/Pucker/Bloat/Reconstruct, kẹp biên độ
//! `0,15·cạnh ngắn`, kiểm Jacobian cục bộ mỗi dab, codec `f16q64+zstd+base64url` và ghép
//! `b = b_faces ∘ b_manual` (`REQ-R05-16..18`, `warp-math.md` §6).
#![forbid(unsafe_code)]

use std::ops::RangeInclusive;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::abs_caps::{JACOBIAN_MAX, JACOBIAN_MIN, MANUAL_MAX_SHORT_EDGE};
use super::field::ELLIPSE;
use super::{FieldGrid, LiquifyManualParams, V2};

/// Tên codec của lưới liquify tay (`contracts/liquify.schema.json`).
pub const MANUAL_CODEC: &str = "f16q64+zstd+base64url";
/// Kích thước cạnh tối đa của lưới liquify tay.
pub const MANUAL_MAX_GRID_SIDE: u16 = 2048;
/// Ngưỡng cảnh báo dung lượng nén zstd: 0,75 MiB (`REQ-R05-17`).
pub const MANUAL_WARN_BYTES: usize = 768 * 1024;
/// Giới hạn cứng dung lượng nén zstd: 1 MiB (`REQ-R05-17`).
pub const MANUAL_LIMIT_BYTES: usize = 1024 * 1024;
/// Mức nén zstd theo `warp-math.md` §6.
pub const MANUAL_ZSTD_LEVEL: i32 = 3;
/// Hệ số lượng tử 16-bit điểm cố định: `64 × 1024 = 65 536` đơn vị trên cạnh dài chuẩn hóa
/// (= bước `1/64 px` ở cạnh dài tham chiếu 1024 px, tức `1/64 px × (cạnh dài / 1024)`).
///
/// Dùng `i16` điểm cố định thay vì IEEE-754 binary16 vì IEEE f16 chỉ còn bước `1/8 px` (sai số
/// tới `1/16 px` > `1/64 px`) gần trần `0,15·cạnh ngắn`, trong khi `i16` giữ đúng 2 byte/thành
/// phần, phủ tới `±0,5` (> 3× trần `0,15`) và bảo đảm sai số round-trip `≤ 1/128 px chuẩn hóa`.
pub const MANUAL_QUANT_SCALE: f64 = 65_536.0;

const MAX_ENCODED_DATA_LEN: usize = (MANUAL_LIMIT_BYTES * 4).div_ceil(3);
const MANUAL_MAX_SHORT_EDGE_F64: f64 = 0.15;
const _: () = {
    #[allow(clippy::cast_possible_truncation)]
    let as_f32 = MANUAL_MAX_SHORT_EDGE_F64 as f32;
    assert!(as_f32.to_bits() == MANUAL_MAX_SHORT_EDGE.to_bits());
};
const DAB_SIGMA_RATIO: f64 = 0.45;
const PUSH_GAIN: f64 = 0.5;
const RADIAL_GAIN: f64 = 0.05;
const RECONSTRUCT_GAIN: f64 = 0.35;
const LOCAL_FOLD_BISECT_STEPS: usize = 6;
const B64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Công cụ cọ liquify tay (`contracts/liquify_types.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LiquifyBrushTool {
    Push,
    Pucker,
    Bloat,
    Reconstruct,
}

/// Một dab liquify tay ở toạ độ chuẩn hóa theo cạnh dài (`contracts/liquify_types.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyDab {
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
}

/// Kết quả áp một dab lên [`ManualGrid`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DabOutcome {
    /// Hệ số biên độ thực áp trong `[0, 1]` (`< 1` khi bộ giữ Jacobian cục bộ phải thu nhỏ dab).
    pub scale: f32,
    /// `true` nếu có nút bị kẹp bởi `‖U_m‖ ≤ 0,15·cạnh ngắn`.
    pub clamped: bool,
    /// `true` nếu dab bị thu nhỏ để giữ `det J ∈ [0,25; 4]` trên vùng dab ± 2 ô.
    pub fold_limited: bool,
}

/// Kết quả mã hóa `ManualGrid` sang `LiquifyManualParams`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedManualGrid {
    pub params: LiquifyManualParams,
    /// Dung lượng byte sau nén zstd (trước base64url).
    pub compressed_bytes: usize,
    /// `true` khi `compressed_bytes > 0,75 MiB` (`REQ-R05-17`).
    pub size_warning: bool,
}

/// Lỗi khởi tạo hoặc codec của [`ManualGrid`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ManualGridError {
    #[error("invalid manual grid dimensions: {w}x{h}")]
    InvalidDimensions { w: u16, h: u16 },
    #[error("manual grid data length mismatch: expected {expected}, got {actual}")]
    LengthMismatch { expected: usize, actual: usize },
    #[error("unsupported manual grid codec: {0}")]
    InvalidCodec(String),
    #[error("invalid base64url payload")]
    InvalidBase64,
    #[error("invalid zstd payload or size mismatch")]
    InvalidZstd,
    #[error("compressed manual grid ({bytes} bytes) exceeds limit ({limit} bytes)")]
    TooLarge { bytes: usize, limit: usize },
    #[error("non-finite displacement value in manual grid")]
    NonFinite,
}

/// Lưới dịch ngược `U_m` (`b_manual(v) = v + U_m(v)`) ở toạ độ chuẩn hóa theo cạnh dài.
///
/// Nút `(i, j)` đặt tại tâm ô `((i + 0,5) / L_g, (j + 0,5) / L_g)` với `L_g = max(w, h)`, nên
/// bước lưới đẳng hướng `Δx = Δy = 1 / L_g` và khớp trực tiếp lấy mẫu song tuyến `ClampToEdge`
/// của GPU.
#[derive(Debug, Clone, PartialEq)]
pub struct ManualGrid {
    pub w: u16,
    pub h: u16,
    pub u: Vec<[f32; 2]>,
}

/// Dấu chân Gaussian `K(x) = exp(−d² / (2·(0,45·r_b)²))`, cắt bằng 0 khi `d ≥ r_b`.
#[must_use]
pub fn dab_footprint(dist: f64, radius: f64) -> f64 {
    if !dist.is_finite() || !radius.is_finite() || radius <= 0.0 || dist < 0.0 || dist >= radius {
        return 0.0;
    }
    let sigma = DAB_SIGMA_RATIO * radius;
    (-dist * dist / (2.0 * sigma * sigma)).exp()
}

impl ManualGrid {
    /// Tạo lưới 0 kích thước `w × h` (`1..=2048`).
    ///
    /// # Errors
    /// [`ManualGridError::InvalidDimensions`] khi `w` hoặc `h` ngoài `1..=2048`.
    pub fn new(w: u16, h: u16) -> Result<Self, ManualGridError> {
        validate_dims(w, h)?;
        let len = usize::from(w) * usize::from(h);
        Ok(Self {
            w,
            h,
            u: vec![[0.0, 0.0]; len],
        })
    }

    /// Tạo lưới `⌈cạnh/8⌉` cho kích thước ảnh `image_w × image_h`, giữ tỷ lệ khung nếu vượt `2048`.
    ///
    /// # Errors
    /// [`ManualGridError::InvalidDimensions`] khi một cạnh ảnh bằng 0.
    pub fn for_image(image_w: u32, image_h: u32) -> Result<Self, ManualGridError> {
        if image_w == 0 || image_h == 0 {
            return Err(ManualGridError::InvalidDimensions { w: 0, h: 0 });
        }
        let mut gw = u64::from(image_w.div_ceil(8));
        let mut gh = u64::from(image_h.div_ceil(8));
        let cap = u64::from(MANUAL_MAX_GRID_SIDE);
        if gw > cap || gh > cap {
            let long = gw.max(gh);
            gw = (gw * cap).div_ceil(long).clamp(1, cap);
            gh = (gh * cap).div_ceil(long).clamp(1, cap);
        }
        #[allow(clippy::cast_possible_truncation)] // đã kẹp trong 1..=2048
        Self::new(gw as u16, gh as u16)
    }

    /// Khởi tạo lưới từ bộ đệm sẵn có, kiểm kích thước và tính hữu hạn.
    ///
    /// # Errors
    /// Trả lỗi khi kích thước ngoài `1..=2048`, độ dài lệch `w * h`, hoặc có giá trị `NaN`/`Inf`.
    pub fn from_vec(w: u16, h: u16, u: Vec<[f32; 2]>) -> Result<Self, ManualGridError> {
        validate_dims(w, h)?;
        let expected = usize::from(w) * usize::from(h);
        if u.len() != expected {
            return Err(ManualGridError::LengthMismatch {
                expected,
                actual: u.len(),
            });
        }
        if !u.iter().all(|&[x, y]| x.is_finite() && y.is_finite()) {
            return Err(ManualGridError::NonFinite);
        }
        Ok(Self { w, h, u })
    }

    /// Cạnh dài lưới `max(w, h)`.
    #[must_use]
    pub fn long_side(&self) -> f64 {
        f64::from(self.w.max(self.h))
    }

    /// Cạnh ngắn chuẩn hóa `min(w, h) / max(w, h)` ∈ `(0, 1]`.
    #[must_use]
    pub fn short_edge_norm(&self) -> f64 {
        f64::from(self.w.min(self.h)) / self.long_side()
    }

    /// Trần biên độ dịch `0,15·cạnh ngắn` trong toạ độ chuẩn hóa theo cạnh dài (`REQ-R05-16`).
    #[must_use]
    pub fn max_displacement(&self) -> f64 {
        MANUAL_MAX_SHORT_EDGE_F64 * self.short_edge_norm()
    }

    /// Vị trí nút `(i, j)` ở toạ độ chuẩn hóa theo cạnh dài.
    #[must_use]
    pub fn node_pos(&self, i: u16, j: u16) -> V2 {
        let inv = 1.0 / self.long_side();
        V2::new((f64::from(i) + 0.5) * inv, (f64::from(j) + 0.5) * inv)
    }

    /// `true` khi mọi nút dịch bằng 0.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.u.iter().all(|&[x, y]| x == 0.0 && y == 0.0)
    }

    /// Áp một dab (`Push` / `Pucker` / `Bloat` / `Reconstruct`), kẹp biên độ `0,15·cạnh ngắn` và
    /// giữ `det J ∈ [0,25; 4]` trên vùng dab ± 2 ô bằng tìm kiếm nhị phân 6 bước (`warp-math.md` §6).
    pub fn apply_dab(
        &mut self,
        tool: LiquifyBrushTool,
        dab: LiquifyDab,
        radius: f32,
        pressure: f32,
    ) -> DabOutcome {
        let noop = DabOutcome {
            scale: 1.0,
            clamped: false,
            fold_limited: false,
        };
        if !radius.is_finite()
            || radius <= 0.0
            || !pressure.is_finite()
            || pressure <= 0.0
            || !dab.x.is_finite()
            || !dab.y.is_finite()
        {
            return noop;
        }
        if matches!(tool, LiquifyBrushTool::Push)
            && (!dab.dx.is_finite() || !dab.dy.is_finite() || (dab.dx == 0.0 && dab.dy == 0.0))
        {
            return noop;
        }

        let center = V2::new(f64::from(dab.x), f64::from(dab.y));
        let delta = V2::new(f64::from(dab.dx), f64::from(dab.dy));
        let radius_f = f64::from(radius);
        let p_prime = f64::from(pressure.clamp(0.0, 100.0)) / 100.0;
        let Some((xs, ys)) = self.dab_box(center, radius_f) else {
            return noop;
        };

        let saved = self.snapshot_box(&xs, &ys);
        let jac_cols = xs.start().saturating_sub(2)..=(*xs.end() + 2).min(usize::from(self.w) - 1);
        let jac_rows = ys.start().saturating_sub(2)..=(*ys.end() + 2).min(usize::from(self.h) - 1);

        let clamped = self.write_dab_box(&saved, &xs, &ys, tool, center, delta, radius_f, p_prime);
        if self.jacobian_ok_region(&jac_cols, &jac_rows) {
            return DabOutcome {
                scale: 1.0,
                clamped,
                fold_limited: false,
            };
        }

        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for _ in 0..LOCAL_FOLD_BISECT_STEPS {
            let mid = f64::midpoint(lo, hi);
            let _ = self.write_dab_box(
                &saved,
                &xs,
                &ys,
                tool,
                center,
                delta,
                radius_f,
                p_prime * mid,
            );
            if self.jacobian_ok_region(&jac_cols, &jac_rows) {
                lo = mid;
            } else {
                hi = mid;
            }
        }

        let clamped = if lo == 0.0 {
            self.restore_box(&saved, &xs, &ys);
            false
        } else {
            self.write_dab_box(
                &saved,
                &xs,
                &ys,
                tool,
                center,
                delta,
                radius_f,
                p_prime * lo,
            )
        };
        #[allow(clippy::cast_possible_truncation)] // scale ∈ [0, 1]
        DabOutcome {
            scale: lo as f32,
            clamped,
            fold_limited: true,
        }
    }

    /// `det J` của `b_manual(v) = v + U_m(v)` tại mọi nút (sai phân trung tâm, một phía ở mép).
    pub fn node_jacobians(&self) -> impl Iterator<Item = f64> + '_ {
        let w = usize::from(self.w);
        let h = usize::from(self.h);
        (0..w * h).map(move |k| self.node_jacobian_at(k % w, k / w))
    }

    /// `true` khi mọi nút trên lưới thỏa `det J ∈ [0,25; 4]`.
    #[must_use]
    pub fn jacobian_ok(&self) -> bool {
        let range = f64::from(JACOBIAN_MIN)..=f64::from(JACOBIAN_MAX);
        self.node_jacobians()
            .all(|det| det.is_finite() && range.contains(&det))
    }

    /// Nội suy song tuyến `U_m(v)` ở toạ độ chuẩn hóa theo cạnh dài (`ClampToEdge`).
    #[must_use]
    pub fn sample(&self, v_norm: V2) -> V2 {
        if !v_norm.x.is_finite() || !v_norm.y.is_finite() {
            return V2::default();
        }
        let long = self.long_side();
        let gx = (v_norm.x * long - 0.5).clamp(0.0, f64::from(self.w - 1));
        let gy = (v_norm.y * long - 0.5).clamp(0.0, f64::from(self.h - 1));
        bilinear(&self.u, usize::from(self.w), usize::from(self.h), gx, gy)
    }

    /// Ánh xạ ngược `b_manual(v) = v + U_m(v)` ở toạ độ chuẩn hóa theo cạnh dài.
    #[must_use]
    pub fn map_inverse(&self, v_norm: V2) -> V2 {
        v_norm + self.sample(v_norm)
    }

    /// Dịch `U_m` tại toạ độ pixel `v_px` quy về pixel (cạnh dài `long_edge_px`).
    #[must_use]
    pub fn sample_px(&self, v_px: V2, long_edge_px: f64) -> V2 {
        if !long_edge_px.is_finite() || long_edge_px <= 0.0 {
            return V2::default();
        }
        self.sample(v_px * (1.0 / long_edge_px)) * long_edge_px
    }

    /// Ánh xạ ngược `b_manual(v_px)` trong hệ pixel.
    #[must_use]
    pub fn map_inverse_px(&self, v_px: V2, long_edge_px: f64) -> V2 {
        v_px + self.sample_px(v_px, long_edge_px)
    }

    /// Ánh xạ thuận `f_manual = b_manual⁻¹` bằng lặp Newton giảm chấn (dùng cho số đo landmark và
    /// đường thẳng nền khi `det J ∈ [0,25; 4]`).
    #[must_use]
    pub fn map_forward(&self, src_norm: V2) -> V2 {
        if self.is_zero() || !src_norm.x.is_finite() || !src_norm.y.is_finite() {
            return src_norm;
        }
        let step = 0.25 / self.long_side();
        let inv_2h = 0.5 / step;
        let mut v = src_norm - self.sample(src_norm);
        for _ in 0..12 {
            let res = self.map_inverse(v) - src_norm;
            if res.norm() < 1e-9 {
                break;
            }
            let bx = (self.map_inverse(V2::new(v.x + step, v.y))
                - self.map_inverse(V2::new(v.x - step, v.y)))
                * inv_2h;
            let by = (self.map_inverse(V2::new(v.x, v.y + step))
                - self.map_inverse(V2::new(v.x, v.y - step)))
                * inv_2h;
            let det = bx.x * by.y - by.x * bx.y;
            if det.abs() < 1e-6 {
                v = src_norm - self.sample(v);
            } else {
                let dx = (by.y * res.x - by.x * res.y) / det;
                let dy = (-bx.y * res.x + bx.x * res.y) / det;
                v = V2::new(v.x - dx, v.y - dy);
            }
        }
        v
    }

    /// Mã hóa lưới theo `f16q64+zstd+base64url` (zstd level 3, ≤ 1 MiB, cảnh báo > 0,75 MiB).
    ///
    /// # Errors
    /// Trả lỗi khi kích thước/độ dài sai, có giá trị không hữu hạn, nén zstd lỗi hoặc dữ liệu sau
    /// nén vượt quá 1 MiB.
    pub fn encode(&self) -> Result<EncodedManualGrid, ManualGridError> {
        validate_dims(self.w, self.h)?;
        let expected = usize::from(self.w) * usize::from(self.h);
        if self.u.len() != expected {
            return Err(ManualGridError::LengthMismatch {
                expected,
                actual: self.u.len(),
            });
        }
        let mut raw = Vec::with_capacity(expected * 4);
        for &[ux, uy] in &self.u {
            if !ux.is_finite() || !uy.is_finite() {
                return Err(ManualGridError::NonFinite);
            }
            let qx = quantize_i16(ux);
            let qy = quantize_i16(uy);
            raw.extend_from_slice(&qx.to_le_bytes());
            raw.extend_from_slice(&qy.to_le_bytes());
        }
        let compressed = zstd::bulk::compress(&raw, MANUAL_ZSTD_LEVEL)
            .map_err(|_| ManualGridError::InvalidZstd)?;
        if compressed.len() > MANUAL_LIMIT_BYTES {
            return Err(ManualGridError::TooLarge {
                bytes: compressed.len(),
                limit: MANUAL_LIMIT_BYTES,
            });
        }
        let compressed_bytes = compressed.len();
        let size_warning = compressed_bytes > MANUAL_WARN_BYTES;
        let data = b64url_encode(&compressed);
        Ok(EncodedManualGrid {
            params: LiquifyManualParams {
                grid_w: self.w,
                grid_h: self.h,
                codec: MANUAL_CODEC.to_owned(),
                data,
            },
            compressed_bytes,
            size_warning,
        })
    }

    /// Giải mã chặt `LiquifyManualParams` (`f16q64+zstd+base64url`).
    ///
    /// # Errors
    /// Từ chối kích thước ngoài `1..=2048`, codec khác `f16q64+zstd+base64url`, base64url không
    /// chuẩn tắc, payload nén > 1 MiB, hoặc dữ liệu zstd hỏng/lệch kích thước lưới.
    pub fn decode(params: &LiquifyManualParams) -> Result<Self, ManualGridError> {
        validate_dims(params.grid_w, params.grid_h)?;
        if params.codec != MANUAL_CODEC {
            return Err(ManualGridError::InvalidCodec(params.codec.clone()));
        }
        if params.data.len() > MAX_ENCODED_DATA_LEN {
            return Err(ManualGridError::TooLarge {
                bytes: params.data.len() * 3 / 4,
                limit: MANUAL_LIMIT_BYTES,
            });
        }
        let compressed = b64url_decode(&params.data)?;
        if compressed.is_empty() {
            return Err(ManualGridError::InvalidZstd);
        }
        if compressed.len() > MANUAL_LIMIT_BYTES {
            return Err(ManualGridError::TooLarge {
                bytes: compressed.len(),
                limit: MANUAL_LIMIT_BYTES,
            });
        }
        let nodes = usize::from(params.grid_w) * usize::from(params.grid_h);
        let expected_raw = nodes * 4;
        let raw = zstd::bulk::decompress(&compressed, expected_raw)
            .map_err(|_| ManualGridError::InvalidZstd)?;
        if raw.len() != expected_raw {
            return Err(ManualGridError::InvalidZstd);
        }
        #[allow(clippy::cast_possible_truncation)] // 65 536 biểu diễn chính xác trong f32
        let inv_scale = 1.0_f32 / (MANUAL_QUANT_SCALE as f32);
        let mut u = Vec::with_capacity(nodes);
        for chunk in raw.chunks_exact(4) {
            let qx = i16::from_le_bytes([chunk[0], chunk[1]]);
            let qy = i16::from_le_bytes([chunk[2], chunk[3]]);
            u.push([f32::from(qx) * inv_scale, f32::from(qy) * inv_scale]);
        }
        Ok(Self {
            w: params.grid_w,
            h: params.grid_h,
            u,
        })
    }

    fn dab_box(
        &self,
        center: V2,
        radius: f64,
    ) -> Option<(RangeInclusive<usize>, RangeInclusive<usize>)> {
        let long = self.long_side();
        let w = usize::from(self.w);
        let h = usize::from(self.h);
        let lo_x = ((center.x - radius) * long - 0.5).floor();
        let hi_x = ((center.x + radius) * long - 0.5).ceil();
        let lo_y = ((center.y - radius) * long - 0.5).floor();
        let hi_y = ((center.y + radius) * long - 0.5).ceil();
        if hi_x < 0.0 || hi_y < 0.0 || lo_x >= f64::from(self.w) || lo_y >= f64::from(self.h) {
            return None;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // đã kẹp vào [0, w-1] và [0, h-1]
        let (x0, x1) = (
            lo_x.max(0.0) as usize,
            (hi_x.min(f64::from(self.w - 1)) as usize).min(w - 1),
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (y0, y1) = (
            lo_y.max(0.0) as usize,
            (hi_y.min(f64::from(self.h - 1)) as usize).min(h - 1),
        );
        (x0 <= x1 && y0 <= y1).then_some((x0..=x1, y0..=y1))
    }

    fn snapshot_box(
        &self,
        xs: &RangeInclusive<usize>,
        ys: &RangeInclusive<usize>,
    ) -> Vec<[f32; 2]> {
        let w = usize::from(self.w);
        let box_w = xs.end() - xs.start() + 1;
        let box_h = ys.end() - ys.start() + 1;
        let mut out = Vec::with_capacity(box_w * box_h);
        for j in ys.clone() {
            let row = j * w;
            out.extend_from_slice(&self.u[row + *xs.start()..=row + *xs.end()]);
        }
        out
    }

    fn restore_box(
        &mut self,
        saved: &[[f32; 2]],
        xs: &RangeInclusive<usize>,
        ys: &RangeInclusive<usize>,
    ) {
        let w = usize::from(self.w);
        let box_w = xs.end() - xs.start() + 1;
        for (dy, j) in ys.clone().enumerate() {
            let row = j * w;
            let src = &saved[dy * box_w..(dy + 1) * box_w];
            self.u[row + *xs.start()..=row + *xs.end()].copy_from_slice(src);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn write_dab_box(
        &mut self,
        saved: &[[f32; 2]],
        xs: &RangeInclusive<usize>,
        ys: &RangeInclusive<usize>,
        tool: LiquifyBrushTool,
        center: V2,
        delta: V2,
        radius: f64,
        eff_pressure: f64,
    ) -> bool {
        let w = usize::from(self.w);
        let box_w = xs.end() - xs.start() + 1;
        let max_disp = self.max_displacement();
        let inv_long = 1.0 / self.long_side();
        let mut clamped = false;

        for (ry, j) in ys.clone().enumerate() {
            #[allow(clippy::cast_precision_loss)] // j < 2048
            let py = (j as f64 + 0.5) * inv_long;
            let row = j * w;
            let saved_row = &saved[ry * box_w..(ry + 1) * box_w];
            for (rx, i) in xs.clone().enumerate() {
                #[allow(clippy::cast_precision_loss)] // i < 2048
                let px = (i as f64 + 0.5) * inv_long;
                let rel = V2::new(px - center.x, py - center.y);
                let dist = rel.norm();
                let orig = saved_row[rx];
                if dist >= radius {
                    self.u[row + i] = orig;
                    continue;
                }
                let k = dab_footprint(dist, radius);
                let s = eff_pressure * k;
                let (mut nx, mut ny) = match tool {
                    LiquifyBrushTool::Push => (
                        f64::from(orig[0]) - s * PUSH_GAIN * delta.x,
                        f64::from(orig[1]) - s * PUSH_GAIN * delta.y,
                    ),
                    LiquifyBrushTool::Pucker => (
                        f64::from(orig[0]) + s * RADIAL_GAIN * rel.x,
                        f64::from(orig[1]) + s * RADIAL_GAIN * rel.y,
                    ),
                    LiquifyBrushTool::Bloat => (
                        f64::from(orig[0]) - s * RADIAL_GAIN * rel.x,
                        f64::from(orig[1]) - s * RADIAL_GAIN * rel.y,
                    ),
                    LiquifyBrushTool::Reconstruct => {
                        let keep = (1.0 - s * RECONSTRUCT_GAIN).max(0.0);
                        (f64::from(orig[0]) * keep, f64::from(orig[1]) * keep)
                    }
                };
                let len = nx.hypot(ny);
                if len > max_disp && len > 0.0 {
                    let ratio = max_disp / len;
                    nx *= ratio;
                    ny *= ratio;
                    clamped = true;
                }
                #[allow(clippy::cast_possible_truncation)] // contract lưu f32
                {
                    self.u[row + i] = [nx as f32, ny as f32];
                }
            }
        }
        clamped
    }

    fn node_jacobian_at(&self, col: usize, row: usize) -> f64 {
        let cols = usize::from(self.w);
        let rows = usize::from(self.h);
        let long = self.long_side();
        let c0 = col.saturating_sub(1);
        let c1 = (col + 1).min(cols - 1);
        let r0 = row.saturating_sub(1);
        let r1 = (row + 1).min(rows - 1);

        let diff = |lo_idx: usize, hi_idx: usize, span: usize| -> V2 {
            if span == 0 {
                return V2::default();
            }
            #[allow(clippy::cast_precision_loss)] // span ∈ {1, 2}
            let scale = long / (span as f64);
            let lo_u = self.u[lo_idx];
            let hi_u = self.u[hi_idx];
            V2::new(
                (f64::from(hi_u[0]) - f64::from(lo_u[0])) * scale,
                (f64::from(hi_u[1]) - f64::from(lo_u[1])) * scale,
            )
        };

        let partial_x = diff(row * cols + c0, row * cols + c1, c1 - c0);
        let partial_y = diff(r0 * cols + col, r1 * cols + col, r1 - r0);
        (1.0 + partial_x.x) * (1.0 + partial_y.y) - partial_y.x * partial_x.y
    }

    fn jacobian_ok_region(&self, xs: &RangeInclusive<usize>, ys: &RangeInclusive<usize>) -> bool {
        let range = f64::from(JACOBIAN_MIN)..=f64::from(JACOBIAN_MAX);
        for j in ys.clone() {
            for i in xs.clone() {
                let det = self.node_jacobian_at(i, j);
                if !det.is_finite() || !range.contains(&det) {
                    return false;
                }
            }
        }
        true
    }
}

/// Nội suy song tuyến trường mặt `FieldGrid` tại toạ độ pixel `v_px` (0 ngoài hộp elip).
#[must_use]
pub fn sample_field_grid(grid: &FieldGrid, v_px: V2) -> V2 {
    if grid.n < 2 {
        return V2::default();
    }
    let f = grid.frame.to_face(v_px);
    if !f.x.is_finite() || !f.y.is_finite() || f.x.abs() >= ELLIPSE.x || f.y.abs() >= ELLIPSE.y {
        return V2::default();
    }
    let n = usize::from(grid.n);
    let cells = f64::from(grid.n - 1);
    let gx = ((f.x / ELLIPSE.x + 1.0) * 0.5 * cells).clamp(0.0, cells);
    let gy = ((f.y / ELLIPSE.y + 1.0) * 0.5 * cells).clamp(0.0, cells);
    bilinear(&grid.u, n, n, gx, gy)
}

/// Ánh xạ ngược tổng `b(v) = b_faces(b_manual(v))` trong không gian pixel (`REQ-R05-18`,
/// `warp-math.md` §6): liquify tay áp sau các slider khuôn mặt.
#[must_use]
pub fn compose_inverse(
    v_px: V2,
    long_edge_px: f64,
    manual: Option<&ManualGrid>,
    faces_displacement: impl Fn(V2) -> V2,
) -> V2 {
    let after_manual = manual.map_or(v_px, |m| m.map_inverse_px(v_px, long_edge_px));
    after_manual + faces_displacement(after_manual)
}

/// Ánh xạ ngược tổng `b(v) = b_faces(b_manual(v))` dùng danh sách `FieldGrid` (mỗi mặt có falloff
/// riêng; thứ tự slice theo `face_id` tăng dần).
#[must_use]
pub fn compose_faces_and_manual(
    v_px: V2,
    long_edge_px: f64,
    faces: &[FieldGrid],
    manual: Option<&ManualGrid>,
) -> V2 {
    compose_inverse(v_px, long_edge_px, manual, |w_px| {
        faces.iter().fold(V2::default(), |acc, grid| {
            acc + sample_field_grid(grid, w_px)
        })
    })
}

fn validate_dims(w: u16, h: u16) -> Result<(), ManualGridError> {
    if !(1..=MANUAL_MAX_GRID_SIDE).contains(&w) || !(1..=MANUAL_MAX_GRID_SIDE).contains(&h) {
        return Err(ManualGridError::InvalidDimensions { w, h });
    }
    Ok(())
}

fn quantize_i16(value: f32) -> i16 {
    #[allow(clippy::cast_possible_truncation)] // đã kẹp trong i16::MIN..=i16::MAX
    {
        (f64::from(value) * MANUAL_QUANT_SCALE)
            .round()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
    }
}

fn bilinear(u: &[[f32; 2]], w: usize, h: usize, gx: f64, gy: f64) -> V2 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // gx, gy đã kẹp vào [0, w-1]/[0, h-1]
    let (x0, y0) = (gx.floor() as usize, gy.floor() as usize);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    #[allow(clippy::cast_precision_loss)] // x0, y0 ≤ 2048
    let (fx, fy) = (gx - x0 as f64, gy - y0 as f64);

    let at = |x: usize, y: usize| {
        let [vx, vy] = u[y * w + x];
        V2::new(f64::from(vx), f64::from(vy))
    };
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bot = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    top * (1.0 - fy) + bot * fy
}

/// Base64url không đệm chuẩn RFC 4648 §5.
fn b64url_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..=chunk.len() {
            let idx = ((n >> (18 - 6 * i)) & 63) as usize;
            out.push(char::from(B64URL_ALPHABET[idx]));
        }
    }
    out
}

/// Giải mã base64url không đệm chuẩn tắc (từ chối `=`, `len % 4 == 1`, ký tự lạ, bit đệm khác 0).
fn b64url_decode(encoded: &str) -> Result<Vec<u8>, ManualGridError> {
    if encoded.len() % 4 == 1 {
        return Err(ManualGridError::InvalidBase64);
    }
    let mut out = Vec::with_capacity(encoded.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for byte in encoded.bytes() {
        let val = match byte {
            b'A'..=b'Z' => u32::from(byte - b'A'),
            b'a'..=b'z' => u32::from(byte - b'a') + 26,
            b'0'..=b'9' => u32::from(byte - b'0') + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return Err(ManualGridError::InvalidBase64),
        };
        acc = (acc << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            #[allow(clippy::cast_possible_truncation)] // đã lấy đúng 8 bit cao
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    if acc != 0 {
        return Err(ManualGridError::InvalidBase64);
    }
    Ok(out)
}
