//! SPEC-P04 T-P04-07 — N05+N06: camera-native → ×`wb_mul` → `cam_to_work` → nén gamut → working
//! Rec.2020. GPU gộp hai node trong `literaw-gpu/shaders/color/color_base.wgsl`; tham chiếu CPU là
//! [`color_base_px`], và chuỗi [`WhiteBalanceNode`] → [`ColorBaseNode`] cho cùng bit.
use std::sync::Arc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use literaw_color::ColorError;
use literaw_color::cct::xy_from_cct_duv;
use literaw_color::dng::CameraColorModel;
use literaw_color::gamut::{CompressConsts, gamut_compress};
use rayon::prelude::*;
use tracing::{debug_span, field};

use super::exposure::{BaseEv, ExposureResolved};
use super::wb::{self, TINT_TO_DUV};
use crate::graph::cache::{CacheEntry, CachePayload};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::params::DevelopParams;

/// Trị lớn nhất của binary16. Working lưu RGBA16F, nên đầu vào và đầu ra bị kẹp ở đây để 2¹⁶ không
/// thành Inf (REQ-P04-19).
pub const F16_MAX: f32 = 65504.0;

/// `flags` bit 3: nén gamut (contract: luôn bật).
const FLAG_GAMUT_COMPRESS: u32 = 1 << 3;
/// `flags` bit 4: N07 gộp vào kernel.
const FLAG_FUSE_EXPOSURE: u32 = 1 << 4;

/// Số pixel giữa hai lần kiểm tra hủy.
const CHUNK_PX: usize = 4096;

/// Uniform N05+N06 — `#[repr(C)]`, 224 byte (xem `shaders/color/common.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct ColorBaseParamsGpu {
    pub wb_mul: [f32; 4],
    /// Ba cột, mỗi cột đệm 16 byte.
    pub cam_to_work: [[f32; 4]; 3],
    pub work_to_prophoto: [[f32; 4]; 3],
    pub prophoto_to_work: [[f32; 4]; 3],
    pub hsm_dims: [u32; 4],
    pub look_dims: [u32; 4],
    pub hsm_blend: f32,
    pub intensity: f32,
    pub gc_t: f32,
    pub gc_l: f32,
    pub gc_p: f32,
    pub gc_s: f32,
    pub flags: u32,
    pub exposure_gain: f32,
}

/// Dữ liệu màu của ảnh mà N05/N06 đọc.
#[derive(Debug, Clone)]
pub struct ColorBaseSource {
    pub model: CameraColorModel,
    pub wb_as_shot: Option<[f32; 3]>,
    pub base_ev: BaseEv,
}

impl ColorBaseSource {
    /// Uniform cho `p`; ma trận dựng f64 rồi ép f32 một lần, dùng chung CPU và GPU (plan §5).
    /// Các trường DCP để 0 (T-P04-12), N07 gộp sẵn vào `exposure_gain`
    /// (bit 4 bật khi gain ≠ 1).
    ///
    /// # Errors
    /// Ma trận camera suy biến hoặc white không hợp lệ.
    pub fn resolve(&self, p: &DevelopParams) -> Result<ColorBaseParamsGpu, ColorError> {
        let wb = wb::resolve(&p.wb, self.wb_as_shot, &self.model, None);
        let white = xy_from_cct_duv(wb.temp_k, wb.tint * TINT_TO_DUV);
        let m = self.model.cam_to_work(white)?;
        #[allow(clippy::cast_possible_truncation)]
        let cam_to_work =
            [0, 1, 2].map(|col| [m[0][col] as f32, m[1][col] as f32, m[2][col] as f32, 0.0]);
        let gc = CompressConsts::default();
        let exposure = ExposureResolved::from_params(&p.exposure, self.base_ev);
        let fuse = if exposure.is_identity() {
            0
        } else {
            FLAG_FUSE_EXPOSURE
        };
        Ok(ColorBaseParamsGpu {
            wb_mul: [wb.mul[0], wb.mul[1], wb.mul[2], 0.0],
            cam_to_work,
            gc_t: gc.t,
            gc_l: gc.l,
            gc_p: gc.p,
            gc_s: gc.s,
            flags: FLAG_GAMUT_COMPRESS | fuse,
            exposure_gain: exposure.gain,
            ..Zeroable::zeroed()
        })
    }

    /// Key ext của N06 (plan §5, REQ-P04-22): blake3 của ma trận camera và illuminant.
    #[must_use]
    pub fn camera_model_hash(&self) -> [u8; 32] {
        let mats = &self.model.mats;
        let mut h = blake3::Hasher::new();
        for m in mats.cm.iter().chain(&mats.fm) {
            h.update(&[u8::from(m.is_some())]);
            for v in m.unwrap_or_default().as_flattened() {
                h.update(&v.to_le_bytes());
            }
        }
        for t in mats.illum_cct {
            h.update(&[u8::from(t.is_some())]);
            h.update(&t.unwrap_or_default().to_le_bytes());
        }
        *h.finalize().as_bytes()
    }
}

/// N05: camera-native × multipliers WB.
fn balance(c: [f32; 3], u: &ColorBaseParamsGpu) -> [f32; 3] {
    [0, 1, 2].map(|i| c[i].clamp(-F16_MAX, F16_MAX) * u.wb_mul[i])
}

/// N06: ma trận → nén gamut → gain phơi sáng (N07 fused, 1.0 khi không gộp).
fn to_work(b: [f32; 3], u: &ColorBaseParamsGpu) -> [f32; 3] {
    let m = &u.cam_to_work;
    let work = [0, 1, 2].map(|r| m[0][r] * b[0] + m[1][r] * b[1] + m[2][r] * b[2]);
    let k = CompressConsts {
        t: u.gc_t,
        l: u.gc_l,
        p: u.gc_p,
        s: u.gc_s,
    };
    gamut_compress(work, &k).map(|c| (c * u.exposure_gain).min(F16_MAX))
}

/// Tham chiếu CPU của `color_base.wgsl` cho một pixel camera-native.
#[must_use]
pub fn color_base_px(cam: [f32; 3], u: &ColorBaseParamsGpu) -> [f32; 3] {
    to_work(balance(cam, u), u)
}

/// Áp `f` lên từng pixel `N` kênh, ra RGB. Kích thước theo đầu vào chứ không theo `roi`: khung
/// half-size của N04 nhỏ hơn `roi`.
pub(super) fn map_pixels<const N: usize>(
    id: NodeId,
    input: &NodeInput<'_>,
    f: impl Fn([f32; 3]) -> [f32; 3] + Sync,
) -> Result<CacheEntry, ExecError> {
    let [entry] = input.inputs else {
        return Err(ExecError::Other(format!(
            "{} needs exactly one input",
            id.0
        )));
    };
    let CachePayload::Cpu(src) = &entry.payload else {
        return Err(ExecError::Other(format!("{} needs f32 input", id.0)));
    };
    if src.len() % N != 0 {
        return Err(ExecError::Other(format!(
            "{} input has {} floats, needs {N} per pixel",
            id.0,
            src.len()
        )));
    }
    let mut out = vec![0.0f32; src.len() / N * 3];
    out.par_chunks_mut(CHUNK_PX * 3)
        .zip(src.par_chunks(CHUNK_PX * N))
        .try_for_each(|(dst, src)| {
            if input.cancel.is_cancelled() {
                return Err(ExecError::Cancelled);
            }
            for (o, c) in dst.chunks_exact_mut(3).zip(src.chunks_exact(N)) {
                o.copy_from_slice(&f([c[0], c[1], c[2]]));
            }
            Ok(())
        })?;
    let bytes = size_of_val(out.as_slice()) as u64;
    Ok(CacheEntry::new(
        CachePayload::Cpu(Arc::from(out)),
        bytes,
        id,
        entry.level,
        String::new(),
    ))
}

fn resolve(src: &ColorBaseSource, p: &DevelopParams) -> Result<ColorBaseParamsGpu, ExecError> {
    src.resolve(p).map_err(|e| ExecError::Other(e.to_string()))
}

/// N05 — cân bằng trắng: RGBA của N04 → RGB; bitmask clip ở A không đi tiếp.
pub struct WhiteBalanceNode(pub Arc<ColorBaseSource>);

impl NodeExec for WhiteBalanceNode {
    fn id(&self) -> NodeId {
        NodeId("N05")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let u = resolve(&self.0, p)?;
        map_pixels::<4>(self.id(), &input, |c| balance(c, &u))
    }
}

/// N06 — camera đã cân bằng → working Rec.2020 tuyến tính, nén gamut.
pub struct ColorBaseNode(pub Arc<ColorBaseSource>);

impl NodeExec for ColorBaseNode {
    fn id(&self) -> NodeId {
        NodeId("N06")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let span = debug_span!("node", id = "N06", profile = %p.profile.id, ms = field::Empty);
        let _entered = span.enter();
        let start = Instant::now();
        let mut u = resolve(&self.0, p)?;
        // Chuỗi node không gộp: gain thuộc N07, vì key cache của N06 không chứa exposure.
        u.exposure_gain = 1.0;
        u.flags &= !FLAG_FUSE_EXPOSURE;
        let out = map_pixels::<3>(self.id(), &input, |c| to_work(c, &u))?;
        span.record("ms", start.elapsed().as_secs_f64() * 1e3);
        Ok(out)
    }
}
