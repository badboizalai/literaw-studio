//! DNG Camera Profile (DCP) binary parser (SPEC-P04 REQ-P04-10, AC-P04-05, plan §3.5).
//!
//! Clean-room parser based on the public Adobe DNG Specification (1.6/1.7).
//! Enforces strict bounds and avoids SubIFD recursion (Constitution 12.2).

use crate::ColorError;
use crate::dng::{DngMatrices, illuminant_cct};
use crate::primaries::Mat3;

const TAG_SUB_IFDS: u16 = 330;
const TAG_UNIQUE_CAMERA_MODEL: u16 = 50708;
const TAG_COLOR_MATRIX_1: u16 = 50721;
const TAG_COLOR_MATRIX_2: u16 = 50722;
const TAG_CALIBRATION_ILLUMINANT_1: u16 = 50778;
const TAG_CALIBRATION_ILLUMINANT_2: u16 = 50779;
const TAG_PROFILE_NAME: u16 = 50936;
const TAG_PROFILE_HUE_SAT_MAP_DIMS: u16 = 50937;
const TAG_PROFILE_HUE_SAT_MAP_DATA_1: u16 = 50938;
const TAG_PROFILE_HUE_SAT_MAP_DATA_2: u16 = 50939;
const TAG_PROFILE_EMBED_POLICY: u16 = 50941;
const TAG_PROFILE_COPYRIGHT: u16 = 50942;
const TAG_FORWARD_MATRIX_1: u16 = 50964;
const TAG_FORWARD_MATRIX_2: u16 = 50965;
const TAG_PROFILE_LOOK_TABLE_DIMS: u16 = 50981;
const TAG_PROFILE_LOOK_TABLE_DATA: u16 = 50982;
const TAG_PROFILE_HUE_SAT_MAP_ENCODING: u16 = 51107;
const TAG_PROFILE_LOOK_TABLE_ENCODING: u16 = 51108;
const TAG_BASELINE_EXPOSURE_OFFSET: u16 = 51109;

const TYPE_BYTE: u16 = 1;
const TYPE_ASCII: u16 = 2;
const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;
const TYPE_SRATIONAL: u16 = 10;
const TYPE_FLOAT: u16 = 11;

const HEADER_LEN: usize = 8;
const ENTRY_LEN: usize = 12;
const MAX_CHAIN_PROBE: usize = 8;

/// 3D HSV adjustment table (`ProfileHueSatMapData` or `ProfileLookTableData`).
#[derive(Debug, Clone, PartialEq)]
pub struct HsmTable {
    /// Hue divisions (`1..=limits.max_hue`).
    pub hue_divs: u16,
    /// Saturation divisions (`1..=limits.max_sat`).
    pub sat_divs: u16,
    /// Value divisions (`1..=limits.max_val`).
    pub val_divs: u16,
    /// `true` when the corresponding `*Encoding` tag equals `1` (sRGB gamma on the V axis).
    pub srgb_gamma_v: bool,
    /// Flattened `(ΔH°, Sscale, Vscale)` entries of length `hue_divs * sat_divs * val_divs`
    /// in DNG file order.
    pub data: Vec<[f32; 3]>,
}

/// Parsed DNG Camera Profile (`IIRC` / `MMCR` TIFF).
#[derive(Debug, Clone, PartialEq)]
pub struct Dcp {
    /// `UniqueCameraModel` (tag 50708), empty when omitted.
    pub unique_camera_model: String,
    /// `ProfileName` (tag 50936), empty when omitted.
    pub profile_name: String,
    /// `ProfileCopyright` (tag 50942), if present.
    pub copyright: Option<String>,
    /// Calibration matrices and illuminant CCTs (`cm[0]` is always `Some`).
    pub mats: DngMatrices,
    /// `ProfileHueSatMapData1/2` (tags 50938/50939).
    pub hsm: [Option<HsmTable>; 2],
    /// `ProfileLookTableData` (tag 50982).
    pub look: Option<HsmTable>,
    /// `ProfileEmbedPolicy` (tag 50941): 0 allow copy, 1 embed if used, 2 never, 3 unrestricted.
    pub embed_policy: u32,
    /// `BaselineExposureOffset` (tag 51109) in EV (added to base EV in SPEC-P05).
    pub baseline_exposure_offset: f32,
    /// BLAKE3 digest of the raw DCP file bytes.
    pub file_hash: [u8; 32],
}

/// Resource limits enforced by [`parse_dcp`] (plan §3.5, REQ-P04-10, Constitution 12.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DcpLimits {
    /// Maximum accepted file size in bytes (default: 8 MiB).
    pub max_bytes: usize,
    /// Maximum hue divisions for HSM/Look tables (default: 90).
    pub max_hue: u16,
    /// Maximum saturation divisions for HSM/Look tables (default: 30).
    pub max_sat: u16,
    /// Maximum value divisions for HSM/Look tables (default: 30).
    pub max_val: u16,
    /// Maximum IFD entries in IFD0 (default: 64).
    pub max_ifd_entries: u16,
}

impl Default for DcpLimits {
    fn default() -> Self {
        Self {
            max_bytes: 8 * 1024 * 1024,
            max_hue: 90,
            max_sat: 30,
            max_val: 30,
            max_ifd_entries: 64,
        }
    }
}

#[derive(Clone, Copy)]
enum Endian {
    Little,
    Big,
}

impl Endian {
    fn u16(self, b: &[u8]) -> u16 {
        let arr = [b[0], b[1]];
        match self {
            Self::Little => u16::from_le_bytes(arr),
            Self::Big => u16::from_be_bytes(arr),
        }
    }

    fn u32(self, b: &[u8]) -> u32 {
        let arr = [b[0], b[1], b[2], b[3]];
        match self {
            Self::Little => u32::from_le_bytes(arr),
            Self::Big => u32::from_be_bytes(arr),
        }
    }

    fn i32(self, b: &[u8]) -> i32 {
        let arr = [b[0], b[1], b[2], b[3]];
        match self {
            Self::Little => i32::from_le_bytes(arr),
            Self::Big => i32::from_be_bytes(arr),
        }
    }

    fn f32(self, b: &[u8]) -> f32 {
        f32::from_bits(self.u32(b))
    }
}

fn value_slice<'a>(
    bytes: &'a [u8],
    entry: &'a [u8],
    endian: Endian,
    count: u32,
    elem_size: usize,
) -> Result<&'a [u8], ColorError> {
    let count_usize =
        usize::try_from(count).map_err(|_| ColorError::DcpInvalid("tag count overflow"))?;
    let byte_len = count_usize
        .checked_mul(elem_size)
        .ok_or(ColorError::DcpInvalid("tag size overflow"))?;
    if byte_len <= 4 {
        return Ok(&entry[8..8 + byte_len]);
    }
    let offset = usize::try_from(endian.u32(&entry[8..12]))
        .map_err(|_| ColorError::DcpInvalid("invalid tag offset"))?;
    if offset < HEADER_LEN {
        return Err(ColorError::DcpInvalid("tag offset overlaps header"));
    }
    let end = offset
        .checked_add(byte_len)
        .ok_or(ColorError::DcpInvalid("tag offset overflow"))?;
    bytes
        .get(offset..end)
        .ok_or(ColorError::DcpInvalid("truncated tag data"))
}

fn read_string(
    bytes: &[u8],
    entry: &[u8],
    endian: Endian,
    ty: u16,
    count: u32,
) -> Result<String, ColorError> {
    if ty != TYPE_ASCII && ty != TYPE_BYTE {
        return Err(ColorError::DcpInvalid("invalid string tag type"));
    }
    let mut raw = value_slice(bytes, entry, endian, count, 1)?;
    while raw.last() == Some(&0) {
        raw = &raw[..raw.len() - 1];
    }
    let s = std::str::from_utf8(raw).map_err(|_| ColorError::DcpInvalid("invalid utf-8 string"))?;
    Ok(s.to_owned())
}

fn read_u16_scalar(
    bytes: &[u8],
    entry: &[u8],
    endian: Endian,
    ty: u16,
    count: u32,
) -> Result<u16, ColorError> {
    if ty != TYPE_SHORT || count != 1 {
        return Err(ColorError::DcpInvalid("invalid short tag"));
    }
    let raw = value_slice(bytes, entry, endian, 1, 2)?;
    Ok(endian.u16(raw))
}

fn read_u32_scalar(
    bytes: &[u8],
    entry: &[u8],
    endian: Endian,
    ty: u16,
    count: u32,
) -> Result<u32, ColorError> {
    if ty != TYPE_LONG || count != 1 {
        return Err(ColorError::DcpInvalid("invalid long tag"));
    }
    let raw = value_slice(bytes, entry, endian, 1, 4)?;
    Ok(endian.u32(raw))
}

fn read_srational(endian: Endian, raw: &[u8]) -> Result<f64, ColorError> {
    let num = endian.i32(&raw[0..4]);
    let den = endian.i32(&raw[4..8]);
    if den == 0 {
        return Err(ColorError::DcpInvalid("zero rational denominator"));
    }
    Ok(f64::from(num) / f64::from(den))
}

fn read_mat3(
    bytes: &[u8],
    entry: &[u8],
    endian: Endian,
    ty: u16,
    count: u32,
) -> Result<Mat3, ColorError> {
    if ty != TYPE_SRATIONAL || count != 9 {
        return Err(ColorError::DcpInvalid("invalid matrix tag"));
    }
    let raw = value_slice(bytes, entry, endian, 9, 8)?;
    let mut vals = [0.0f64; 9];
    for (i, slot) in vals.iter_mut().enumerate() {
        *slot = read_srational(endian, &raw[i * 8..i * 8 + 8])?;
    }
    Ok([
        [vals[0], vals[1], vals[2]],
        [vals[3], vals[4], vals[5]],
        [vals[6], vals[7], vals[8]],
    ])
}

fn read_dims(
    bytes: &[u8],
    entry: &[u8],
    endian: Endian,
    ty: u16,
    count: u32,
    lim: &DcpLimits,
) -> Result<(u16, u16, u16), ColorError> {
    if ty != TYPE_LONG || count != 3 {
        return Err(ColorError::DcpInvalid("invalid table dims tag"));
    }
    let raw = value_slice(bytes, entry, endian, 3, 4)?;
    let h = u16::try_from(endian.u32(&raw[0..4]))
        .map_err(|_| ColorError::DcpInvalid("table dims out of bounds"))?;
    let s = u16::try_from(endian.u32(&raw[4..8]))
        .map_err(|_| ColorError::DcpInvalid("table dims out of bounds"))?;
    let v = u16::try_from(endian.u32(&raw[8..12]))
        .map_err(|_| ColorError::DcpInvalid("table dims out of bounds"))?;
    if h == 0 || s == 0 || v == 0 || h > lim.max_hue || s > lim.max_sat || v > lim.max_val {
        return Err(ColorError::DcpInvalid("table dims out of bounds"));
    }
    Ok((h, s, v))
}

fn read_encoding(
    bytes: &[u8],
    entry: &[u8],
    endian: Endian,
    ty: u16,
    count: u32,
) -> Result<bool, ColorError> {
    match read_u32_scalar(bytes, entry, endian, ty, count)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(ColorError::DcpInvalid("invalid table encoding")),
    }
}

fn read_float_slice<'a>(
    bytes: &'a [u8],
    entry: &'a [u8],
    endian: Endian,
    ty: u16,
    count: u32,
) -> Result<&'a [u8], ColorError> {
    if ty != TYPE_FLOAT {
        return Err(ColorError::DcpInvalid("invalid table data type"));
    }
    value_slice(bytes, entry, endian, count, 4)
}

fn decode_table(
    dims: (u16, u16, u16),
    raw: &[u8],
    endian: Endian,
    srgb_gamma_v: bool,
) -> Result<HsmTable, ColorError> {
    let (h, s, v) = dims;
    let cells = usize::from(h)
        .checked_mul(usize::from(s))
        .and_then(|n| n.checked_mul(usize::from(v)))
        .ok_or(ColorError::DcpInvalid("table size overflow"))?;
    let expected_bytes = cells
        .checked_mul(12)
        .ok_or(ColorError::DcpInvalid("table size overflow"))?;
    if raw.len() != expected_bytes {
        return Err(ColorError::DcpInvalid("table data length mismatch"));
    }
    let mut data = Vec::with_capacity(cells);
    for chunk in raw.chunks_exact(12) {
        let dh = endian.f32(&chunk[0..4]);
        let ds = endian.f32(&chunk[4..8]);
        let dv = endian.f32(&chunk[8..12]);
        if !dh.is_finite() || !ds.is_finite() || !dv.is_finite() {
            return Err(ColorError::DcpInvalid("non-finite table value"));
        }
        data.push([dh, ds, dv]);
    }
    Ok(HsmTable {
        hue_divs: h,
        sat_divs: s,
        val_divs: v,
        srgb_gamma_v,
        data,
    })
}

fn reject_chained_ifd(
    bytes: &[u8],
    endian: Endian,
    ifd0_offset: u32,
    mut next: u32,
) -> Result<(), ColorError> {
    if next == 0 {
        return Ok(());
    }
    let mut visited = Vec::with_capacity(MAX_CHAIN_PROBE + 1);
    visited.push(ifd0_offset);
    for _ in 0..MAX_CHAIN_PROBE {
        if visited.contains(&next) {
            return Err(ColorError::DcpInvalid("cyclic ifd"));
        }
        visited.push(next);
        let Ok(off) = usize::try_from(next) else {
            break;
        };
        let Some(cnt_end) = off.checked_add(2) else {
            break;
        };
        let Some(cnt_bytes) = bytes.get(off..cnt_end) else {
            break;
        };
        let cnt = usize::from(endian.u16(cnt_bytes));
        let Some(next_pos) = cnt
            .checked_mul(ENTRY_LEN)
            .and_then(|n| cnt_end.checked_add(n))
        else {
            break;
        };
        let Some(next_end) = next_pos.checked_add(4) else {
            break;
        };
        let Some(next_bytes) = bytes.get(next_pos..next_end) else {
            break;
        };
        next = endian.u32(next_bytes);
        if next == 0 {
            break;
        }
    }
    Err(ColorError::DcpInvalid("multiple ifds not supported"))
}

#[derive(Default)]
struct ParsedTags<'a> {
    unique_camera_model: String,
    profile_name: String,
    copyright: Option<String>,
    mats: DngMatrices,
    hsm_dims: Option<(u16, u16, u16)>,
    hsm_raw1: Option<&'a [u8]>,
    hsm_raw2: Option<&'a [u8]>,
    hsm_srgb_v: bool,
    look_dims: Option<(u16, u16, u16)>,
    look_raw: Option<&'a [u8]>,
    look_srgb_v: bool,
    embed_policy: u32,
    baseline_exposure_offset: f32,
}

impl<'a> ParsedTags<'a> {
    fn apply(
        &mut self,
        bytes: &'a [u8],
        entry: &'a [u8],
        endian: Endian,
        tag: u16,
        lim: &DcpLimits,
    ) -> Result<(), ColorError> {
        let ty = endian.u16(&entry[2..4]);
        let count = endian.u32(&entry[4..8]);
        match tag {
            TAG_SUB_IFDS => return Err(ColorError::DcpInvalid("subifd not allowed")),
            TAG_UNIQUE_CAMERA_MODEL => {
                self.unique_camera_model = read_string(bytes, entry, endian, ty, count)?;
            }
            TAG_COLOR_MATRIX_1 => {
                self.mats.cm[0] = Some(read_mat3(bytes, entry, endian, ty, count)?);
            }
            TAG_COLOR_MATRIX_2 => {
                self.mats.cm[1] = Some(read_mat3(bytes, entry, endian, ty, count)?);
            }
            TAG_CALIBRATION_ILLUMINANT_1 => {
                self.mats.illum_cct[0] =
                    illuminant_cct(read_u16_scalar(bytes, entry, endian, ty, count)?);
            }
            TAG_CALIBRATION_ILLUMINANT_2 => {
                self.mats.illum_cct[1] =
                    illuminant_cct(read_u16_scalar(bytes, entry, endian, ty, count)?);
            }
            TAG_PROFILE_NAME => self.profile_name = read_string(bytes, entry, endian, ty, count)?,
            TAG_PROFILE_HUE_SAT_MAP_DIMS => {
                self.hsm_dims = Some(read_dims(bytes, entry, endian, ty, count, lim)?);
            }
            TAG_PROFILE_HUE_SAT_MAP_DATA_1 => {
                self.hsm_raw1 = Some(read_float_slice(bytes, entry, endian, ty, count)?);
            }
            TAG_PROFILE_HUE_SAT_MAP_DATA_2 => {
                self.hsm_raw2 = Some(read_float_slice(bytes, entry, endian, ty, count)?);
            }
            TAG_PROFILE_EMBED_POLICY => {
                let policy = read_u32_scalar(bytes, entry, endian, ty, count)?;
                if policy > 3 {
                    return Err(ColorError::DcpInvalid("invalid embed policy"));
                }
                self.embed_policy = policy;
            }
            TAG_PROFILE_COPYRIGHT => {
                self.copyright = Some(read_string(bytes, entry, endian, ty, count)?);
            }
            TAG_FORWARD_MATRIX_1 => {
                self.mats.fm[0] = Some(read_mat3(bytes, entry, endian, ty, count)?);
            }
            TAG_FORWARD_MATRIX_2 => {
                self.mats.fm[1] = Some(read_mat3(bytes, entry, endian, ty, count)?);
            }
            TAG_PROFILE_LOOK_TABLE_DIMS => {
                self.look_dims = Some(read_dims(bytes, entry, endian, ty, count, lim)?);
            }
            TAG_PROFILE_LOOK_TABLE_DATA => {
                self.look_raw = Some(read_float_slice(bytes, entry, endian, ty, count)?);
            }
            TAG_PROFILE_HUE_SAT_MAP_ENCODING => {
                self.hsm_srgb_v = read_encoding(bytes, entry, endian, ty, count)?;
            }
            TAG_PROFILE_LOOK_TABLE_ENCODING => {
                self.look_srgb_v = read_encoding(bytes, entry, endian, ty, count)?;
            }
            TAG_BASELINE_EXPOSURE_OFFSET => {
                if ty != TYPE_SRATIONAL || count != 1 {
                    return Err(ColorError::DcpInvalid("invalid baseline exposure offset"));
                }
                let raw = value_slice(bytes, entry, endian, 1, 8)?;
                #[allow(clippy::cast_possible_truncation)]
                let ev = read_srational(endian, raw)? as f32;
                self.baseline_exposure_offset = ev;
            }
            // TAG_PROFILE_TONE_CURVE (50940) is intentionally ignored per Q-P04-04.
            _ => {}
        }
        Ok(())
    }

    fn into_dcp(self, endian: Endian, bytes: &[u8]) -> Result<Dcp, ColorError> {
        if self.mats.cm[0].is_none() {
            return Err(ColorError::DcpInvalid("missing color matrix 1"));
        }
        let hsm = match (self.hsm_dims, self.hsm_raw1, self.hsm_raw2) {
            (None, None, None) => [None, None],
            (Some(dims), Some(r1), r2) => {
                let t1 = decode_table(dims, r1, endian, self.hsm_srgb_v)?;
                let t2 = match r2 {
                    Some(raw) => Some(decode_table(dims, raw, endian, self.hsm_srgb_v)?),
                    None => None,
                };
                [Some(t1), t2]
            }
            (None, Some(_) | None, Some(_)) | (None, Some(_), None) => {
                return Err(ColorError::DcpInvalid("missing hsm dims"));
            }
            (Some(_), None, _) => return Err(ColorError::DcpInvalid("missing hsm data 1")),
        };
        let look = match (self.look_dims, self.look_raw) {
            (None, None) => None,
            (Some(dims), Some(raw)) => Some(decode_table(dims, raw, endian, self.look_srgb_v)?),
            (None, Some(_)) => return Err(ColorError::DcpInvalid("missing look dims")),
            (Some(_), None) => return Err(ColorError::DcpInvalid("missing look data")),
        };
        Ok(Dcp {
            unique_camera_model: self.unique_camera_model,
            profile_name: self.profile_name,
            copyright: self.copyright,
            mats: self.mats,
            hsm,
            look,
            embed_policy: self.embed_policy,
            baseline_exposure_offset: self.baseline_exposure_offset,
            file_hash: *blake3::hash(bytes).as_bytes(),
        })
    }
}

/// Parse and validate a DCP file from raw bytes under `lim`.
pub fn parse_dcp(bytes: &[u8], lim: &DcpLimits) -> Result<Dcp, ColorError> {
    if bytes.len() > lim.max_bytes {
        return Err(ColorError::DcpInvalid("file too large"));
    }
    if bytes.len() < HEADER_LEN {
        return Err(ColorError::DcpInvalid("truncated header"));
    }
    let endian = match &bytes[0..4] {
        b"IIRC" => Endian::Little,
        b"MMCR" => Endian::Big,
        _ => return Err(ColorError::DcpInvalid("invalid magic")),
    };
    let ifd0_u32 = endian.u32(&bytes[4..8]);
    let ifd0 =
        usize::try_from(ifd0_u32).map_err(|_| ColorError::DcpInvalid("invalid ifd offset"))?;
    if ifd0 < HEADER_LEN {
        return Err(ColorError::DcpInvalid("invalid ifd offset"));
    }
    let entries_start = ifd0
        .checked_add(2)
        .ok_or(ColorError::DcpInvalid("ifd size overflow"))?;
    let cnt_bytes = bytes
        .get(ifd0..entries_start)
        .ok_or(ColorError::DcpInvalid("truncated ifd"))?;
    let entry_count = endian.u16(cnt_bytes);
    if entry_count > lim.max_ifd_entries {
        return Err(ColorError::DcpInvalid("too many ifd entries"));
    }
    let entries_bytes = usize::from(entry_count)
        .checked_mul(ENTRY_LEN)
        .ok_or(ColorError::DcpInvalid("ifd size overflow"))?;
    let entries_end = entries_start
        .checked_add(entries_bytes)
        .ok_or(ColorError::DcpInvalid("ifd size overflow"))?;
    let next_end = entries_end
        .checked_add(4)
        .ok_or(ColorError::DcpInvalid("ifd size overflow"))?;
    if next_end > bytes.len() {
        return Err(ColorError::DcpInvalid("truncated ifd"));
    }
    let next_ifd = endian.u32(&bytes[entries_end..next_end]);
    reject_chained_ifd(bytes, endian, ifd0_u32, next_ifd)?;

    let mut seen_tags = Vec::with_capacity(usize::from(entry_count));
    let mut parsed = ParsedTags::default();

    for i in 0..usize::from(entry_count) {
        let pos = entries_start + i * ENTRY_LEN;
        let entry = &bytes[pos..pos + ENTRY_LEN];
        let tag = endian.u16(&entry[0..2]);
        if seen_tags.contains(&tag) {
            return Err(ColorError::DcpInvalid("duplicate tag"));
        }
        seen_tags.push(tag);
        parsed.apply(bytes, entry, endian, tag, lim)?;
    }

    parsed.into_dcp(endian, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAG_SUB_IFDS: u16 = 330;
    const TAG_UNIQUE_CAMERA_MODEL: u16 = 50708;
    const TAG_COLOR_MATRIX_1: u16 = 50721;
    const TAG_CALIBRATION_ILLUMINANT_1: u16 = 50778;
    const TAG_PROFILE_HUE_SAT_MAP_DIMS: u16 = 50937;
    const TAG_PROFILE_HUE_SAT_MAP_DATA_1: u16 = 50938;
    const TAG_PROFILE_HUE_SAT_MAP_DATA_2: u16 = 50939;
    const TAG_PROFILE_EMBED_POLICY: u16 = 50941;
    const TAG_PROFILE_HUE_SAT_MAP_ENCODING: u16 = 51107;
    const TAG_BASELINE_EXPOSURE_OFFSET: u16 = 51109;

    fn le_entry(tag: u16, ty: u16, count: u32, val: [u8; 4]) -> [u8; 12] {
        let mut out = [0u8; 12];
        out[0..2].copy_from_slice(&tag.to_le_bytes());
        out[2..4].copy_from_slice(&ty.to_le_bytes());
        out[4..8].copy_from_slice(&count.to_le_bytes());
        out[8..12].copy_from_slice(&val);
        out
    }

    fn build_minimal_le(extra_entries: &[(u16, u16, u32, Vec<u8>)], include_cm1: bool) -> Vec<u8> {
        let mut tags: Vec<(u16, u16, u32, Vec<u8>)> = extra_entries.to_vec();
        if include_cm1 {
            let mut cm = Vec::with_capacity(72);
            for i in 0..9 {
                let num: i32 = if i % 4 == 0 { 10_000 } else { 0 };
                let den: i32 = 10_000;
                cm.extend_from_slice(&num.to_le_bytes());
                cm.extend_from_slice(&den.to_le_bytes());
            }
            tags.push((TAG_COLOR_MATRIX_1, 10, 9, cm));
        }
        tags.sort_by_key(|t| t.0);
        let count = u16::try_from(tags.len()).expect("tag count fits u16");
        let ifd_size = 2 + usize::from(count) * 12 + 4;
        let mut buf = Vec::new();
        buf.extend_from_slice(b"IIRC");
        buf.extend_from_slice(&8u32.to_le_bytes());
        buf.extend_from_slice(&count.to_le_bytes());
        let mut data_offset = 8 + ifd_size;
        let mut payload = Vec::new();
        for (tag, ty, cnt, raw) in &tags {
            let mut val = [0u8; 4];
            if raw.len() <= 4 {
                val[..raw.len()].copy_from_slice(raw);
            } else {
                let off = u32::try_from(data_offset).expect("offset fits u32");
                val = off.to_le_bytes();
                payload.extend_from_slice(raw);
                data_offset += raw.len();
            }
            buf.extend_from_slice(&le_entry(*tag, *ty, *cnt, val));
        }
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&payload);
        buf
    }

    // TC-UNIT-COLOR-019
    #[test]
    fn tc_unit_color_019_minimal_valid_le_and_hash() {
        let bytes = build_minimal_le(
            &[(
                TAG_CALIBRATION_ILLUMINANT_1,
                3,
                1,
                21u16.to_le_bytes().to_vec(),
            )],
            true,
        );
        let dcp = parse_dcp(&bytes, &DcpLimits::default()).expect("minimal DCP must parse");
        assert_eq!(dcp.unique_camera_model, "");
        assert_eq!(dcp.profile_name, "");
        assert_eq!(dcp.copyright, None);
        assert_eq!(dcp.embed_policy, 0);
        assert_eq!(dcp.baseline_exposure_offset.to_bits(), 0);
        assert_eq!(dcp.mats.illum_cct, [Some(6504.0), None]);
        assert_eq!(
            dcp.mats.cm[0],
            Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
        );
        assert_eq!(dcp.file_hash, *blake3::hash(&bytes).as_bytes());
    }

    // TC-UNIT-COLOR-019
    #[test]
    fn tc_unit_color_019_rejects_magic_and_truncation() {
        let lim = DcpLimits::default();
        assert!(matches!(
            parse_dcp(&[], &lim),
            Err(ColorError::DcpInvalid(_))
        ));
        assert!(matches!(
            parse_dcp(b"IIRC", &lim),
            Err(ColorError::DcpInvalid(_))
        ));
        let mut bad_magic = build_minimal_le(&[], true);
        bad_magic[0..4].copy_from_slice(b"II\x2a\x00");
        assert!(matches!(
            parse_dcp(&bad_magic, &lim),
            Err(ColorError::DcpInvalid(_))
        ));
        let valid = build_minimal_le(&[], true);
        for cut in 0..valid.len() {
            assert!(
                matches!(
                    parse_dcp(&valid[..cut], &lim),
                    Err(ColorError::DcpInvalid(_))
                ),
                "truncated at {cut} of {} should fail",
                valid.len()
            );
        }
    }

    // TC-UNIT-COLOR-019
    #[test]
    fn tc_unit_color_019_rejects_limits_and_cycles() {
        let mut valid = build_minimal_le(&[], true);
        let tiny_lim = DcpLimits {
            max_bytes: valid.len() - 1,
            ..DcpLimits::default()
        };
        assert!(matches!(
            parse_dcp(&valid, &tiny_lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // Self-loop on next_ifd_offset (1 entry => offset 8 + 2 + 12 = 22)
        valid[22..26].copy_from_slice(&8u32.to_le_bytes());
        assert!(matches!(
            parse_dcp(&valid, &DcpLimits::default()),
            Err(ColorError::DcpInvalid(_))
        ));

        // Two-node IFD cycle: IFD0 -> IFD1 -> IFD0
        let mut two = build_minimal_le(&[], true);
        let ifd1_off = u32::try_from(two.len()).expect("fits u32");
        two[22..26].copy_from_slice(&ifd1_off.to_le_bytes());
        two.extend_from_slice(&0u16.to_le_bytes()); // 0 entries in IFD1
        two.extend_from_slice(&8u32.to_le_bytes()); // points back to IFD0
        assert!(matches!(
            parse_dcp(&two, &DcpLimits::default()),
            Err(ColorError::DcpInvalid(_))
        ));

        // Too many IFD entries
        let mut many = build_minimal_le(&[], true);
        many[8..10].copy_from_slice(&65u16.to_le_bytes());
        assert!(matches!(
            parse_dcp(&many, &DcpLimits::default()),
            Err(ColorError::DcpInvalid(_))
        ));
    }

    // TC-UNIT-COLOR-019
    #[test]
    #[allow(clippy::too_many_lines)]
    fn tc_unit_color_019_rejects_invalid_tags_and_values() {
        let lim = DcpLimits::default();
        // Missing CM1
        let no_cm1 = build_minimal_le(&[(TAG_UNIQUE_CAMERA_MODEL, 2, 4, b"Cam\0".to_vec())], false);
        assert!(matches!(
            parse_dcp(&no_cm1, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // SubIFDs disallowed
        let subifd = build_minimal_le(&[(TAG_SUB_IFDS, 4, 1, 8u32.to_le_bytes().to_vec())], true);
        assert!(matches!(
            parse_dcp(&subifd, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // Duplicate tag
        let dup = build_minimal_le(
            &[
                (TAG_PROFILE_EMBED_POLICY, 4, 1, 0u32.to_le_bytes().to_vec()),
                (TAG_PROFILE_EMBED_POLICY, 4, 1, 1u32.to_le_bytes().to_vec()),
            ],
            true,
        );
        assert!(matches!(
            parse_dcp(&dup, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // Invalid embed policy
        let bad_ep = build_minimal_le(
            &[(TAG_PROFILE_EMBED_POLICY, 4, 1, 4u32.to_le_bytes().to_vec())],
            true,
        );
        assert!(matches!(
            parse_dcp(&bad_ep, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // Invalid encoding
        let bad_enc = build_minimal_le(
            &[(
                TAG_PROFILE_HUE_SAT_MAP_ENCODING,
                4,
                1,
                2u32.to_le_bytes().to_vec(),
            )],
            true,
        );
        assert!(matches!(
            parse_dcp(&bad_enc, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // Zero denominator in BaselineExposureOffset
        let mut zero_den = Vec::new();
        zero_den.extend_from_slice(&1i32.to_le_bytes());
        zero_den.extend_from_slice(&0i32.to_le_bytes());
        let bad_rat = build_minimal_le(&[(TAG_BASELINE_EXPOSURE_OFFSET, 10, 1, zero_den)], true);
        assert!(matches!(
            parse_dcp(&bad_rat, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // Zero dims
        let mut zdims = Vec::new();
        zdims.extend_from_slice(&0u32.to_le_bytes());
        zdims.extend_from_slice(&2u32.to_le_bytes());
        zdims.extend_from_slice(&1u32.to_le_bytes());
        let bad_dims = build_minimal_le(&[(TAG_PROFILE_HUE_SAT_MAP_DIMS, 4, 3, zdims)], true);
        assert!(matches!(
            parse_dcp(&bad_dims, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // HSM dims > 90x30x30
        let mut big_dims = Vec::new();
        big_dims.extend_from_slice(&91u32.to_le_bytes());
        big_dims.extend_from_slice(&1u32.to_le_bytes());
        big_dims.extend_from_slice(&1u32.to_le_bytes());
        let over_dims = build_minimal_le(&[(TAG_PROFILE_HUE_SAT_MAP_DIMS, 4, 3, big_dims)], true);
        assert!(matches!(
            parse_dcp(&over_dims, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // HSM data2 without data1
        let mut one_dim = Vec::new();
        one_dim.extend_from_slice(&1u32.to_le_bytes());
        one_dim.extend_from_slice(&1u32.to_le_bytes());
        one_dim.extend_from_slice(&1u32.to_le_bytes());
        let mut one_triple = Vec::new();
        one_triple.extend_from_slice(&0.0f32.to_le_bytes());
        one_triple.extend_from_slice(&1.0f32.to_le_bytes());
        one_triple.extend_from_slice(&1.0f32.to_le_bytes());
        let only_d2 = build_minimal_le(
            &[
                (TAG_PROFILE_HUE_SAT_MAP_DIMS, 4, 3, one_dim.clone()),
                (TAG_PROFILE_HUE_SAT_MAP_DATA_2, 11, 3, one_triple),
            ],
            true,
        );
        assert!(matches!(
            parse_dcp(&only_d2, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // NaN in HSM data
        let mut nan_triple = Vec::new();
        nan_triple.extend_from_slice(&f32::NAN.to_le_bytes());
        nan_triple.extend_from_slice(&1.0f32.to_le_bytes());
        nan_triple.extend_from_slice(&1.0f32.to_le_bytes());
        let nan_hsm = build_minimal_le(
            &[
                (TAG_PROFILE_HUE_SAT_MAP_DIMS, 4, 3, one_dim),
                (TAG_PROFILE_HUE_SAT_MAP_DATA_1, 11, 3, nan_triple),
            ],
            true,
        );
        assert!(matches!(
            parse_dcp(&nan_hsm, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // Invalid UTF-8 string
        let bad_utf8 = build_minimal_le(
            &[(TAG_UNIQUE_CAMERA_MODEL, 2, 3, vec![0xFF, 0xFE, 0])],
            true,
        );
        assert!(matches!(
            parse_dcp(&bad_utf8, &lim),
            Err(ColorError::DcpInvalid(_))
        ));

        // Huge count (allocation safety)
        let mut huge = build_minimal_le(&[], true);
        // Set CM1 count to u32::MAX (entry starts at offset 10, count at 14..18)
        huge[14..18].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            parse_dcp(&huge, &lim),
            Err(ColorError::DcpInvalid(_))
        ));
    }

    // TC-UNIT-COLOR-019
    #[test]
    fn tc_unit_color_019_fuzz_10k_no_panic() {
        let seed_le = build_minimal_le(
            &[
                (TAG_UNIQUE_CAMERA_MODEL, 2, 5, b"Test\0".to_vec()),
                (
                    TAG_CALIBRATION_ILLUMINANT_1,
                    3,
                    1,
                    21u16.to_le_bytes().to_vec(),
                ),
            ],
            true,
        );
        let lim = DcpLimits::default();
        let mut state: u64 = 0xD0C0_115E_ED00_0001;
        let next_u64 = |s: &mut u64| -> u64 {
            let mut x = *s;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            *s = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        for i in 0..10_000u32 {
            let mut buf = if i % 4 == 0 {
                let len = usize::try_from(next_u64(&mut state) % 512).unwrap_or(0);
                (0..len)
                    .map(|_| (next_u64(&mut state) & 0xFF) as u8)
                    .collect::<Vec<_>>()
            } else {
                let mut b = seed_le.clone();
                if i % 4 == 1 && b.len() >= 4 {
                    b[0..4].copy_from_slice(b"MMCR");
                }
                let flips = 1 + usize::try_from(next_u64(&mut state) % 12).unwrap_or(0);
                for _ in 0..flips {
                    if !b.is_empty() {
                        let idx =
                            usize::try_from(next_u64(&mut state) % (b.len() as u64)).unwrap_or(0);
                        b[idx] ^= (next_u64(&mut state) & 0xFF) as u8;
                    }
                }
                if i % 8 == 3 && !b.is_empty() {
                    let cut = usize::try_from(next_u64(&mut state) % (b.len() as u64)).unwrap_or(0);
                    b.truncate(cut);
                }
                b
            };
            if i % 10 == 0 && buf.len() >= 4 {
                buf[0..4].copy_from_slice(b"IIRC");
            }
            let _ = parse_dcp(&buf, &lim);
        }
    }
}
