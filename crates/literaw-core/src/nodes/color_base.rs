//! SPEC-P04 T-P04-07 — N05+N06: camera-native → ×`wb_mul` → `cam_to_work` → nén gamut → working
//! Rec.2020. GPU gộp hai node trong `literaw-gpu/shaders/color/color_base.wgsl`; tham chiếu CPU là
//! [`color_base_px`], và chuỗi [`WhiteBalanceNode`] → [`ColorBaseNode`] cho cùng bit.
use std::sync::Arc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use literaw_color::ColorError;
use literaw_color::cct::xy_from_cct_duv;
use literaw_color::dcp::{Dcp, DcpTables, HsmTable};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::gamut::{CompressConsts, gamut_compress};
use literaw_color::lrprofile::{LrProfile, Table as LrProfileTable, TableEncoding};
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

/// Failure resolving a camera profile ID from local storage.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProfileResolveError {
    #[error("profile not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(#[from] ColorError),
}

/// Resolved camera profile data applied on top of an image's base [`ColorBaseSource`]
/// (SPEC-P04 REQ-P04-07, -09, -22; SPEC-P05 REQ-P05-08).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedProfile {
    /// Camera matrices overriding the image's DNG/LibRaw matrices, when present.
    pub model: Option<CameraColorModel>,
    /// Packed HSM and/or LookTable for N06, when present.
    pub tables: Option<Arc<DcpTables>>,
    /// DCP `BaselineExposureOffset` in EV (`BaseEv::dcp_offset`).
    pub dcp_ev_offset: f32,
    /// `.lrprofile.json` `base_ev_offset` in EV (`BaseEv::profile_offset`).
    pub profile_ev_offset: f32,
    /// Content hash of the resolved profile data, folded into N05/N06 cache keys (REQ-P04-22).
    pub data_hash: [u8; 32],
}

impl ResolvedProfile {
    /// Builds resolved N06/N07 profile data from a parsed [`Dcp`].
    ///
    /// # Errors
    /// Returns [`ColorError`] if the DCP camera matrices are missing/singular or tables fail to pack.
    pub fn from_dcp(dcp: &Dcp) -> Result<Self, ColorError> {
        let model = CameraColorModel::new(MatrixSource::Dcp, dcp.mats)?;
        let tables = DcpTables::new(dcp)?.map(Arc::new);
        let dcp_ev_offset = dcp.baseline_exposure_offset;
        let data_hash = hash_profile_data(
            b"dcp-v1",
            &dcp.file_hash,
            Some(&model),
            tables.as_deref(),
            dcp_ev_offset,
            0.0,
        );
        Ok(Self {
            model: Some(model),
            tables,
            dcp_ev_offset,
            profile_ev_offset: 0.0,
            data_hash,
        })
    }

    /// Builds resolved N06/N07 profile data from a validated [`LrProfile`].
    ///
    /// # Errors
    /// Returns [`ColorError`] if the profile fails validation, matrices are invalid/singular, or
    /// base64 HSM/Look table data is malformed.
    pub fn from_lrprofile(profile: &LrProfile) -> Result<Self, ColorError> {
        profile.validate()?;
        let model = match &profile.matrices {
            Some(m) if m.cm1.is_some() => {
                let mats = DngMatrices {
                    cm: [m.cm1, m.cm2],
                    fm: [m.fm1, m.fm2],
                    illum_cct: [m.illum1_cct, m.illum2_cct],
                };
                Some(CameraColorModel::new(MatrixSource::Dcp, mats)?)
            }
            Some(m)
                if m.cm2.is_some()
                    || m.fm1.is_some()
                    || m.fm2.is_some()
                    || m.illum1_cct.is_some()
                    || m.illum2_cct.is_some() =>
            {
                return Err(ColorError::ProfileInvalid("matrices"));
            }
            _ => None,
        };
        let hsm = profile
            .hsm
            .as_ref()
            .map(decode_lrprofile_table)
            .transpose()?;
        let look = profile
            .look
            .as_ref()
            .map(decode_lrprofile_table)
            .transpose()?;
        let tables = if hsm.is_some() || look.is_some() {
            let synthetic = Dcp {
                unique_camera_model: String::new(),
                profile_name: profile.id.clone(),
                copyright: None,
                mats: DngMatrices::default(),
                hsm: [hsm, None],
                look,
                embed_policy: 0,
                baseline_exposure_offset: 0.0,
                file_hash: [0; 32],
            };
            DcpTables::new(&synthetic)?.map(Arc::new)
        } else {
            None
        };
        let id_hash = *blake3::hash(profile.id.as_bytes()).as_bytes();
        let data_hash = hash_profile_data(
            b"lrprofile-v1",
            &id_hash,
            model.as_ref(),
            tables.as_deref(),
            0.0,
            profile.base_ev_offset,
        );
        Ok(Self {
            model,
            tables,
            dcp_ev_offset: 0.0,
            profile_ev_offset: profile.base_ev_offset,
            data_hash,
        })
    }
}

/// Resolves a `profile.id` (builtin, `.lrprofile.json`, or `dcp:<hash>`) from local storage.
pub type ProfileLoader =
    Arc<dyn Fn(&str) -> Result<ResolvedProfile, ProfileResolveError> + Send + Sync>;

/// Resolved N05+N06+N07 uniforms, optional packed `DcpTables` (omitted at intensity 0), and
/// effective [`BaseEv`].
#[derive(Debug, Clone, PartialEq)]
pub struct ColorBaseResolved {
    pub params: ColorBaseParamsGpu,
    pub tables: Option<Arc<DcpTables>>,
    pub base_ev: BaseEv,
}

fn hash_profile_data(
    tag: &[u8],
    identity_hash: &[u8; 32],
    model: Option<&CameraColorModel>,
    tables: Option<&DcpTables>,
    dcp_ev_offset: f32,
    profile_ev_offset: f32,
) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(tag);
    h.update(identity_hash);
    if let Some(model) = model {
        h.update(&[1]);
        hash_mats(&mut h, &model.mats);
    } else {
        h.update(&[0]);
    }
    if let Some(t) = tables {
        h.update(&[1]);
        h.update(bytemuck::bytes_of(&t.hsm_dims));
        h.update(bytemuck::bytes_of(&t.look_dims));
        h.update(&t.flags.to_le_bytes());
        h.update(bytemuck::cast_slice(&t.tables));
    } else {
        h.update(&[0]);
    }
    h.update(&dcp_ev_offset.to_le_bytes());
    h.update(&profile_ev_offset.to_le_bytes());
    *h.finalize().as_bytes()
}

fn hash_mats(h: &mut blake3::Hasher, mats: &DngMatrices) {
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
}

fn decode_lrprofile_table(table: &LrProfileTable) -> Result<HsmTable, ColorError> {
    let raw = decode_b64_standard(&table.data_b64)?;
    let cells = usize::from(table.hue_divs)
        .checked_mul(usize::from(table.sat_divs))
        .and_then(|n| n.checked_mul(usize::from(table.val_divs)))
        .ok_or(ColorError::ProfileInvalid("table_dims"))?;
    let expected_bytes = cells
        .checked_mul(12)
        .ok_or(ColorError::ProfileInvalid("table_dims"))?;
    if raw.len() != expected_bytes {
        return Err(ColorError::ProfileInvalid("table_data"));
    }
    let mut data = Vec::with_capacity(cells);
    for chunk in raw.chunks_exact(12) {
        let dh = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let ds = f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        let dv = f32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
        if !dh.is_finite() || !ds.is_finite() || !dv.is_finite() {
            return Err(ColorError::ProfileInvalid("table_data"));
        }
        data.push([dh, ds, dv]);
    }
    Ok(HsmTable {
        hue_divs: u16::from(table.hue_divs),
        sat_divs: u16::from(table.sat_divs),
        val_divs: u16::from(table.val_divs),
        srgb_gamma_v: matches!(table.encoding, TableEncoding::SrgbGamma),
        data,
    })
}

/// Strict RFC 4648 standard base64 decoder (`+`, `/`, optional `=` padding).
fn decode_b64_standard(input: &str) -> Result<Vec<u8>, ColorError> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let bad = || ColorError::ProfileInvalid("table_data");
    if bytes.len() % 4 == 1 {
        return Err(bad());
    }
    let pad = if bytes.len() % 4 == 0 {
        if bytes.ends_with(b"==") {
            2
        } else if bytes.ends_with(b"=") {
            1
        } else {
            0
        }
    } else {
        0
    };
    let data = &bytes[..bytes.len() - pad];
    if data.contains(&b'=') {
        return Err(bad());
    }
    let val = |b: u8| -> Result<u8, ColorError> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(bad()),
        }
    };
    let mut out = Vec::with_capacity(data.len() * 3 / 4);
    let mut chunks = data.chunks_exact(4);
    for chunk in &mut chunks {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        let c = val(chunk[2])?;
        let d = val(chunk[3])?;
        out.push((a << 2) | (b >> 4));
        out.push((b << 4) | (c >> 2));
        out.push((c << 6) | d);
    }
    let rem = chunks.remainder();
    match rem.len() {
        0 => {}
        2 => {
            let a = val(rem[0])?;
            let b = val(rem[1])?;
            if b & 0x0f != 0 {
                return Err(bad());
            }
            out.push((a << 2) | (b >> 4));
        }
        3 => {
            let a = val(rem[0])?;
            let b = val(rem[1])?;
            let c = val(rem[2])?;
            if c & 0x03 != 0 {
                return Err(bad());
            }
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        }
        _ => return Err(bad()),
    }
    Ok(out)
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
    /// N07 gộp sẵn vào `exposure_gain` (bit 4 bật khi gain ≠ 1).
    ///
    /// # Errors
    /// Ma trận camera suy biến hoặc white không hợp lệ.
    pub fn resolve(&self, p: &DevelopParams) -> Result<ColorBaseParamsGpu, ColorError> {
        Ok(self.resolve_profile(p, None)?.params)
    }

    /// Resolves N05+N06+N07 uniforms, optional active [`DcpTables`] (skipped when
    /// `p.profile.intensity == 0` so intensity 0 is bit-identical to matrix-only), and the
    /// effective [`BaseEv`] including DCP / `.lrprofile.json` exposure offsets.
    ///
    /// # Errors
    /// Camera matrices are singular or white chromaticity is invalid.
    pub fn resolve_profile(
        &self,
        p: &DevelopParams,
        profile: Option<&ResolvedProfile>,
    ) -> Result<ColorBaseResolved, ColorError> {
        let model = profile.and_then(|pr| pr.model).unwrap_or(self.model);
        let wb = wb::resolve(&p.wb, self.wb_as_shot, &model, None);
        let white = xy_from_cct_duv(wb.temp_k, wb.tint * TINT_TO_DUV);
        let m = model.cam_to_work(white)?;
        #[allow(clippy::cast_possible_truncation)]
        let cam_to_work =
            [0, 1, 2].map(|col| [m[0][col] as f32, m[1][col] as f32, m[2][col] as f32, 0.0]);
        let gc = CompressConsts::default();
        let base_ev = match profile {
            Some(pr) => self
                .base_ev
                .with_profile_offsets(pr.dcp_ev_offset, pr.profile_ev_offset),
            None => self.base_ev,
        };
        let exposure = ExposureResolved::from_params(&p.exposure, base_ev);
        let fuse = if exposure.is_identity() {
            0
        } else {
            FLAG_FUSE_EXPOSURE
        };
        let active_tables = profile
            .and_then(|pr| pr.tables.as_ref())
            .filter(|_| p.profile.intensity > 0)
            .cloned();
        let (
            work_to_prophoto,
            prophoto_to_work,
            hsm_dims,
            look_dims,
            hsm_blend,
            intensity,
            dcp_flags,
        ) = if let Some(t) = &active_tables {
            (
                t.work_to_prophoto,
                t.prophoto_to_work,
                t.hsm_dims,
                t.look_dims,
                t.hsm_blend(wb.temp_k),
                f32::from(p.profile.intensity) / 100.0,
                t.flags,
            )
        } else {
            ([[0.0; 4]; 3], [[0.0; 4]; 3], [0; 4], [0; 4], 0.0, 0.0, 0)
        };
        let params = ColorBaseParamsGpu {
            wb_mul: [wb.mul[0], wb.mul[1], wb.mul[2], 0.0],
            cam_to_work,
            work_to_prophoto,
            prophoto_to_work,
            hsm_dims,
            look_dims,
            hsm_blend,
            intensity,
            gc_t: gc.t,
            gc_l: gc.l,
            gc_p: gc.p,
            gc_s: gc.s,
            flags: FLAG_GAMUT_COMPRESS | fuse | dcp_flags,
            exposure_gain: exposure.gain,
        };
        Ok(ColorBaseResolved {
            params,
            tables: active_tables,
            base_ev,
        })
    }

    /// Returns a copy with `profile`'s camera model and base EV offsets applied.
    #[must_use]
    pub fn with_profile(&self, profile: Option<&ResolvedProfile>) -> Self {
        let Some(pr) = profile else {
            return self.clone();
        };
        Self {
            model: pr.model.unwrap_or(self.model),
            wb_as_shot: self.wb_as_shot,
            base_ev: self
                .base_ev
                .with_profile_offsets(pr.dcp_ev_offset, pr.profile_ev_offset),
        }
    }

    /// Key ext của N06 (plan §5, REQ-P04-22): blake3 của ma trận camera và illuminant.
    #[must_use]
    pub fn camera_model_hash(&self) -> [u8; 32] {
        let mut h = blake3::Hasher::new();
        hash_mats(&mut h, &self.model.mats);
        *h.finalize().as_bytes()
    }

    /// Key ext của N05/N06 gồm cả hash dữ liệu profile đã phân giải (REQ-P04-22).
    #[must_use]
    pub fn camera_model_hash_with_profile(&self, profile: Option<&ResolvedProfile>) -> [u8; 32] {
        let Some(pr) = profile else {
            return self.camera_model_hash();
        };
        let mut h = blake3::Hasher::new();
        h.update(b"color-model-profile-v1");
        h.update(&self.camera_model_hash());
        h.update(&pr.data_hash);
        *h.finalize().as_bytes()
    }
}

/// N05: camera-native × multipliers WB.
fn balance(c: [f32; 3], u: &ColorBaseParamsGpu) -> [f32; 3] {
    [0, 1, 2].map(|i| c[i].clamp(-F16_MAX, F16_MAX) * u.wb_mul[i])
}

/// N06: ma trận → nén gamut → (DCP HSM/LookTable) → gain phơi sáng (N07 fused, 1.0 khi không gộp).
fn to_work(b: [f32; 3], u: &ColorBaseParamsGpu, dcp: Option<&DcpTables>) -> [f32; 3] {
    let m = &u.cam_to_work;
    let work = [0, 1, 2].map(|r| m[0][r] * b[0] + m[1][r] * b[1] + m[2][r] * b[2]);
    let k = CompressConsts {
        t: u.gc_t,
        l: u.gc_l,
        p: u.gc_p,
        s: u.gc_s,
    };
    let compressed = gamut_compress(work, &k);
    let profiled = match dcp {
        Some(t) => t.apply(compressed.map(|c| c.min(F16_MAX)), u.hsm_blend, u.intensity),
        None => compressed,
    };
    profiled.map(|c| (c * u.exposure_gain).clamp(-F16_MAX, F16_MAX))
}

/// Tham chiếu CPU của `color_base.wgsl` cho một pixel camera-native (không bảng DCP).
#[must_use]
pub fn color_base_px(cam: [f32; 3], u: &ColorBaseParamsGpu) -> [f32; 3] {
    to_work(balance(cam, u), u, None)
}

/// Tham chiếu CPU của `color_base.wgsl` cho một pixel camera-native, kèm bảng DCP/LrProfile nếu có.
#[must_use]
pub fn color_base_px_with_dcp(
    cam: [f32; 3],
    u: &ColorBaseParamsGpu,
    dcp: Option<&DcpTables>,
) -> [f32; 3] {
    to_work(balance(cam, u), u, dcp)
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

fn resolve(
    src: &ColorBaseSource,
    p: &DevelopParams,
    profile: Option<&ResolvedProfile>,
) -> Result<ColorBaseResolved, ExecError> {
    src.resolve_profile(p, profile)
        .map_err(|e| ExecError::Other(e.to_string()))
}

/// N05 — cân bằng trắng: RGBA của N04 → RGB; bitmask clip ở A không đi tiếp.
pub struct WhiteBalanceNode(pub Arc<ColorBaseSource>);

impl WhiteBalanceNode {
    /// Runs N05 using the active profile's camera model when `profile` overrides matrices.
    ///
    /// # Errors
    /// Returns [`ExecError`] if colour matrices fail to resolve or input dimensions are invalid.
    pub fn run_cpu_with_profile(
        &self,
        p: &DevelopParams,
        input: NodeInput<'_>,
        profile: Option<&ResolvedProfile>,
    ) -> Result<CacheEntry, ExecError> {
        let resolved = resolve(&self.0, p, profile)?;
        map_pixels::<4>(self.id(), &input, |c| balance(c, &resolved.params))
    }
}

impl NodeExec for WhiteBalanceNode {
    fn id(&self) -> NodeId {
        NodeId("N05")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        self.run_cpu_with_profile(p, input, None)
    }
}

/// N06 — camera đã cân bằng → working Rec.2020 tuyến tính, nén gamut, áp bảng DCP/LrProfile.
pub struct ColorBaseNode(pub Arc<ColorBaseSource>);

impl ColorBaseNode {
    /// Runs N06 with an optional resolved DCP / `.lrprofile.json` profile (matrices + HSM/Look).
    ///
    /// # Errors
    /// Returns [`ExecError`] if colour matrices fail to resolve or input dimensions are invalid.
    pub fn run_cpu_with_profile(
        &self,
        p: &DevelopParams,
        input: NodeInput<'_>,
        profile: Option<&ResolvedProfile>,
    ) -> Result<CacheEntry, ExecError> {
        let span = debug_span!("node", id = "N06", profile = %p.profile.id, ms = field::Empty);
        let _entered = span.enter();
        let start = Instant::now();
        let mut resolved = resolve(&self.0, p, profile)?;
        // Chuỗi node không gộp: gain thuộc N07, vì key cache của N06 không chứa exposure.
        resolved.params.exposure_gain = 1.0;
        resolved.params.flags &= !FLAG_FUSE_EXPOSURE;
        let dcp = resolved.tables.as_deref();
        let out = map_pixels::<3>(self.id(), &input, |c| to_work(c, &resolved.params, dcp))?;
        span.record("ms", start.elapsed().as_secs_f64() * 1e3);
        Ok(out)
    }
}

impl NodeExec for ColorBaseNode {
    fn id(&self) -> NodeId {
        NodeId("N06")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        self.run_cpu_with_profile(p, input, None)
    }
}
