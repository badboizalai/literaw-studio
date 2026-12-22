//! SPEC-P08 T-P08-09, plan §2.9: định dạng `.lutbin` (LUT chuẩn hóa, f32 LE).
//!
//! Bố cục: magic `LRLUT\0\0\x01` · u32 kind (1=1D, 3=3D, 4=1D+3D) · u32 n1 · u32 n3 ·
//! f32 domain[12] (shaper min/max, 3D min/max) · u8 input_space · 3 byte đệm · dữ liệu 1D rồi 3D.

#![allow(clippy::missing_errors_doc, clippy::must_use_candidate)]

use literaw_color::lut::{CubeFile, Lut1d, Lut3d, LutLimits, resample};

use super::LutInputSpace;

const MAGIC: [u8; 8] = *b"LRLUT\0\0\x01";
const HEADER: usize = 8 + 12 + 48 + 4;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LutbinError {
    #[error("lutbin: bad magic")]
    BadMagic,
    #[error("lutbin: truncated or inconsistent size")]
    Size,
    #[error("lutbin: invalid header field")]
    Header,
}

/// REQ-P08-04: LUT 3D > 65 được lấy mẫu lại về 65³ trước khi lưu.
pub fn normalize(mut f: CubeFile) -> CubeFile {
    if let Some(l) = f.lut3d.take() {
        f.lut3d = Some(if l.size > LutLimits::MAX_3D_NATIVE {
            resample(&l, LutLimits::MAX_3D_NATIVE)
        } else {
            l
        });
    }
    f
}

fn space_byte(s: LutInputSpace) -> u8 {
    match s {
        LutInputSpace::DisplaySrgb => 0,
        LutInputSpace::DisplayRec709G24 => 1,
        LutInputSpace::SceneLogLiteraw => 2,
    }
}

/// `None` nếu `f` không có LUT nào (đầu vào không hợp lệ).
pub fn encode(f: &CubeFile, space: LutInputSpace) -> Option<Vec<u8>> {
    let (kind, n1, n3) = match (&f.shaper, &f.lut3d) {
        (Some(a), Some(b)) => (4u32, a.size, b.size),
        (Some(a), None) => (1, a.size, 0),
        (None, Some(b)) => (3, 0, b.size),
        (None, None) => return None,
    };
    let mut o = Vec::with_capacity(HEADER);
    o.extend_from_slice(&MAGIC);
    for v in [kind, n1, n3] {
        o.extend_from_slice(&v.to_le_bytes());
    }
    let z = ([0.0; 3], [1.0; 3]);
    let d1 = f
        .shaper
        .as_ref()
        .map_or(z, |l| (l.domain_min, l.domain_max));
    let d3 = f.lut3d.as_ref().map_or(z, |l| (l.domain_min, l.domain_max));
    for v in [d1.0, d1.1, d3.0, d3.1].iter().flatten() {
        o.extend_from_slice(&v.to_le_bytes());
    }
    o.extend_from_slice(&[space_byte(space), 0, 0, 0]);
    let data = f
        .shaper
        .iter()
        .map(|l| &l.data)
        .chain(f.lut3d.iter().map(|l| &l.data));
    for px in data.flatten().flatten() {
        o.extend_from_slice(&px.to_le_bytes());
    }
    Some(o)
}

pub fn decode(b: &[u8]) -> Result<(CubeFile, LutInputSpace), LutbinError> {
    if b.len() < HEADER || b[..8] != MAGIC {
        return Err(LutbinError::BadMagic);
    }
    let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let f = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (kind, n1, n3) = (u(8), u(12), u(16));
    let (has1, has3) = match kind {
        1 => (true, false),
        3 => (false, true),
        4 => (true, true),
        _ => return Err(LutbinError::Header),
    };
    let ok1 = (LutLimits::MIN_1D..=LutLimits::MAX_1D).contains(&n1);
    let ok3 = (LutLimits::MIN_3D..=LutLimits::MAX_3D_NATIVE).contains(&n3);
    if (has1 && !ok1) || (!has1 && n1 != 0) || (has3 && !ok3) || (!has3 && n3 != 0) {
        return Err(LutbinError::Header);
    }
    let space = match b[68] {
        0 => LutInputSpace::DisplaySrgb,
        1 => LutInputSpace::DisplayRec709G24,
        2 => LutInputSpace::SceneLogLiteraw,
        _ => return Err(LutbinError::Header),
    };
    let (c1, c3) = (n1 as usize, (n3 as usize).pow(3));
    // Kích thước đã bị chặn bởi giới hạn ở trên nên phép nhân không tràn.
    if b.len() != HEADER + 12 * (c1 + c3) {
        return Err(LutbinError::Size);
    }
    let dom = |i: usize| [f(20 + 12 * i), f(24 + 12 * i), f(28 + 12 * i)];
    let mut pos = HEADER;
    let mut take = |n: usize| -> Vec<[f32; 3]> {
        let v = (0..n)
            .map(|k| [f(pos + 12 * k), f(pos + 12 * k + 4), f(pos + 12 * k + 8)])
            .collect();
        pos += 12 * n;
        v
    };
    let shaper = has1.then(|| Lut1d {
        size: n1,
        domain_min: dom(0),
        domain_max: dom(1),
        data: take(c1),
    });
    let lut3d = has3.then(|| Lut3d {
        size: n3,
        domain_min: dom(2),
        domain_max: dom(3),
        data: take(c3),
    });
    Ok((
        CubeFile {
            title: None,
            shaper,
            lut3d,
        },
        space,
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::cast_precision_loss)]
    use super::*;

    fn lut3(n: u32) -> Lut3d {
        let mut data = Vec::new();
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    let s = (n - 1) as f32;
                    data.push([r as f32 / s, g as f32 / s, b as f32 / s]);
                }
            }
        }
        Lut3d {
            size: n,
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
            data,
        }
    }

    #[test]
    fn roundtrip_and_bad_input() {
        let shaper = Lut1d {
            size: 2,
            domain_min: [0.0; 3],
            domain_max: [2.0; 3],
            data: vec![[0.0; 3], [1.0; 3]],
        };
        let f = CubeFile {
            title: None,
            shaper: Some(shaper),
            lut3d: Some(lut3(3)),
        };
        let b = encode(&f, LutInputSpace::DisplayRec709G24).unwrap();
        assert_eq!(decode(&b).unwrap(), (f, LutInputSpace::DisplayRec709G24));
        assert_eq!(decode(&b[..b.len() - 1]), Err(LutbinError::Size));
        assert_eq!(decode(b"xx"), Err(LutbinError::BadMagic));
    }

    #[test]
    fn normalize_resamples_above_65() {
        let f = CubeFile {
            title: None,
            shaper: None,
            lut3d: Some(lut3(66)),
        };
        assert_eq!(normalize(f).lut3d.unwrap().size, 65);
    }
}
