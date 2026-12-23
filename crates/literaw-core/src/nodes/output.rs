//! SPEC-P04 T-P04-10 — N18: working → DRT v1 → gamut map Oklab → OETF hoặc LUT ICC → lượng tử hóa
//! (plan §3.8, REQ-P04-12..14). GPU: `literaw-gpu/shaders/color/output.wgsl`; tham chiếu CPU là
//! [`OutputTransform::encode`] và [`OutputTransform::quantize`].
use std::sync::Arc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use literaw_color::ColorError;
use literaw_color::drt::{self, DRT_V1};
use literaw_color::gamut::GamutMap;
use literaw_color::icc::TargetKind;
use literaw_color::lut::{Lut3d, tetra};
use literaw_color::primaries::{ADOBE_RGB, DISPLAY_P3, REC2020, SRGB};
use literaw_color::transfer::Transfer;
use literaw_gpu::nodes::output::BLUE_NOISE_R16;
use rayon::prelude::*;
use tracing::{debug_span, field};

use crate::graph::cache::{CacheEntry, CachePayload};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::params::DevelopParams;

/// Độ sâu bit đầu ra; giá trị là `OutputParams.out_bits`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BitDepth {
    U8 = 8,
    U16 = 16,
    F32 = 32,
}

/// Đích của N18 (contract `color_types.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutputTarget {
    pub kind: TargetKind,
    /// Hash của ICC đích khi `kind = IccLut`.
    pub icc_hash: Option<[u8; 16]>,
    pub bits: BitDepth,
    /// Blue-noise, chỉ có tác dụng ở 8-bit.
    pub dither: bool,
}

impl OutputTarget {
    /// Key ext của N18 (plan §5, REQ-P04-22): đích, ICC, bit, dither và phiên bản DRT.
    #[must_use]
    pub fn key_ext(&self) -> Vec<u8> {
        let mut k = vec![
            self.kind as u8,
            self.bits as u8,
            u8::from(self.dither),
            u8::from(self.icc_hash.is_some()),
        ];
        k.extend(self.icc_hash.unwrap_or_default());
        k.extend(drt::IMPL_VERSION.as_bytes());
        k
    }
}

/// Uniform N18 — `#[repr(C)]`, 288 byte (xem `shaders/color/output.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct OutputParamsGpu {
    /// Ba cột, mỗi cột đệm 16 byte.
    pub work_to_target: [[f32; 4]; 3],
    pub work_to_lms: [[f32; 4]; 3],
    pub lms_to_work: [[f32; 4]; 3],
    pub oklab_m2: [[f32; 4]; 3],
    pub oklab_m2_inv: [[f32; 4]; 3],
    pub transfer: u32,
    pub gamma: f32,
    pub knee: f32,
    pub search_iters: u32,
    pub out_bits: u32,
    pub dither: u32,
    pub lut_size: u32,
    pub roi_origin_x: u32,
    pub roi_origin_y: u32,
    pub pad: [u32; 3],
}

/// N18 đã giải quyết cho một đích.
pub struct OutputTransform {
    target: OutputTarget,
    map: GamutMap,
    transfer: Transfer,
    lut: Option<Arc<Lut3d>>,
}

impl OutputTransform {
    /// `lut` là LUT của `IccTransformCache::get_or_bake`, cần khi và chỉ khi `kind = IccLut`. Đường
    /// ICC gamut-map vào Rec.2020 (miền của LUT); phần vượt gamut đích do moxcms kẹp lúc bake.
    ///
    /// # Errors
    /// `lut` thiếu hoặc thừa so với `kind`.
    pub fn new(target: OutputTarget, lut: Option<Arc<Lut3d>>) -> Result<Self, ColorError> {
        if lut.is_some() != (target.kind == TargetKind::IccLut) {
            return Err(ColorError::IccInvalid("LUT must match target kind"));
        }
        let (gamut, transfer) = match target.kind {
            TargetKind::Srgb => (SRGB, Transfer::Srgb),
            TargetKind::DisplayP3 => (DISPLAY_P3, Transfer::DISPLAY_P3),
            TargetKind::AdobeRgbCompatible => (ADOBE_RGB, Transfer::AdobeRgb),
            TargetKind::Rec2020 => (REC2020, Transfer::Rec2020),
            // Lưới LUT mã hóa sRGB-TRC (CHG-0040).
            TargetKind::IccLut => (REC2020, Transfer::Srgb),
        };
        Ok(Self {
            target,
            map: GamutMap::new(gamut)?,
            transfer,
            lut,
        })
    }

    /// Uniform GPU; `origin` là toạ độ toàn ảnh của pixel (0, 0).
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn params(&self, origin: [u32; 2]) -> OutputParamsGpu {
        let m = self.map.gpu_matrices();
        OutputParamsGpu {
            work_to_target: m[0],
            work_to_lms: m[1],
            lms_to_work: m[2],
            oklab_m2: m[3],
            oklab_m2_inv: m[4],
            transfer: match self.target.kind {
                TargetKind::Srgb | TargetKind::DisplayP3 => 1,
                TargetKind::AdobeRgbCompatible => 2,
                TargetKind::Rec2020 => 3,
                TargetKind::IccLut => 4,
            },
            gamma: 563.0 / 256.0,
            knee: self.map.knee as f32,
            search_iters: self.map.iters,
            out_bits: self.target.bits as u32,
            dither: u32::from(self.target.dither),
            lut_size: self.lut.as_ref().map_or(0, |l| l.size),
            roi_origin_x: origin[0],
            roi_origin_y: origin[1],
            pad: [0; 3],
        }
    }

    /// Working → giá trị mã hóa của đích trong [0, 1], chưa lượng tử hóa.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn encode(&self, x: [f32; 3]) -> [f32; 3] {
        let t = self.map.map(drt::forward(x, &DRT_V1));
        let e = t.map(|v| self.transfer.encode(f64::from(v)) as f32);
        self.lut.as_ref().map_or(e, |l| tetra(l, e))
    }

    /// Mã nguyên 8/16-bit của `e` tại pixel `(x, y)` toàn ảnh; `F32` giữ nguyên `e`.
    #[must_use]
    pub fn quantize(&self, e: [f32; 3], x: u32, y: u32) -> [f32; 3] {
        let (max, threshold) = match self.target.bits {
            BitDepth::F32 => return e,
            BitDepth::U8 if self.target.dither => (255.0, blue_noise(x, y)),
            BitDepth::U8 => (255.0, 0.5),
            BitDepth::U16 => (65535.0, 0.5),
        };
        e.map(|v| (v * max + threshold).floor().clamp(0.0, max))
    }
}

/// Ngưỡng blue-noise trong (0, 1), lặp mỗi 64 pixel.
fn blue_noise(x: u32, y: u32) -> f32 {
    let i = (y % 64 * 64 + x % 64) as usize * 2;
    let half = u16::from_le_bytes([BLUE_NOISE_R16[i], BLUE_NOISE_R16[i + 1]]);
    // binary16 dương → f32: dời mantissa rồi đổi bias số mũ 15 → 127.
    f32::from_bits(u32::from(half) << 13) * 2f32.powi(112)
}

/// N18 — RGB working của N17 → RGB đã mã hóa cho đích: mã 0..=255 hoặc 0..=65535 ở `CpuU16`, `F32`
/// ở `Cpu`.
pub struct OutputNode(pub Arc<OutputTransform>);

impl NodeExec for OutputNode {
    fn id(&self) -> NodeId {
        NodeId("N18")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let t = &self.0;
        let span = debug_span!("node", id = "N18", profile = %p.profile.id,
            target = ?t.target.kind, ms = field::Empty);
        let _entered = span.enter();
        let start = Instant::now();
        let [entry] = input.inputs else {
            return Err(ExecError::Other("N18 needs exactly one input".into()));
        };
        let CachePayload::Cpu(src) = &entry.payload else {
            return Err(ExecError::Other("N18 needs f32 input".into()));
        };
        let roi = input.roi;
        // Dither theo toạ độ toàn ảnh nên khung phải đúng cỡ roi.
        if src.is_empty() || src.len() as u64 != u64::from(roi.w) * u64::from(roi.h) * 3 {
            return Err(ExecError::Other(format!(
                "N18 input has {} floats, roi is {}x{}",
                src.len(),
                roi.w,
                roi.h
            )));
        }
        let row = roi.w as usize * 3;
        let mut out = vec![0.0f32; src.len()];
        out.par_chunks_mut(row)
            .zip(src.par_chunks(row))
            .zip(roi.y..roi.y + roi.h)
            .try_for_each(|((dst, src), y)| {
                if input.cancel.is_cancelled() {
                    return Err(ExecError::Cancelled);
                }
                for ((o, c), x) in dst
                    .chunks_exact_mut(3)
                    .zip(src.chunks_exact(3))
                    .zip(roi.x..)
                {
                    o.copy_from_slice(&t.quantize(t.encode([c[0], c[1], c[2]]), x, y));
                }
                Ok(())
            })?;
        let (payload, bytes) = if t.target.bits == BitDepth::F32 {
            let bytes = size_of_val(out.as_slice());
            (CachePayload::Cpu(Arc::from(out)), bytes)
        } else {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=65535
            let codes: Arc<[u16]> = out.into_iter().map(|v| v as u16).collect();
            let bytes = size_of_val(&*codes);
            (CachePayload::CpuU16(codes), bytes)
        };
        span.record("ms", start.elapsed().as_secs_f64() * 1e3);
        Ok(CacheEntry::new(
            payload,
            bytes as u64,
            self.id(),
            entry.level,
            String::new(),
        ))
    }
}
