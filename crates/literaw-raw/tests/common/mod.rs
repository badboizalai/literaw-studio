//! Synthetic DNG with embedded JPEG previews, shared by the preview tests and bench.
#![allow(clippy::unwrap_used, dead_code)]

/// `(tag, type, count, value bytes)`; types: 1 BYTE, 2 ASCII, 3 SHORT, 4 LONG.
pub type Entry = (u16, u16, u32, Vec<u8>);

/// Header-only JPEG (SOI, COM padding, SOF, SOS, EOI) declaring `w`×`h`.
pub fn jpeg(w: u16, h: u16, sof: u8) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xFE, 0x00, 0x42];
    out.extend_from_slice(&[0; 64]);
    out.extend_from_slice(&[0xFF, sof, 0x00, 0x11, 8]);
    out.extend_from_slice(&h.to_be_bytes());
    out.extend_from_slice(&w.to_be_bytes());
    out.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    out.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x0C, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0]);
    out.extend_from_slice(&[0x12, 0x34, 0xFF, 0xD9]);
    out
}

fn short(tag: u16, v: u16) -> Entry {
    (tag, 3, 1, v.to_le_bytes().to_vec())
}

fn long(tag: u16, v: u32) -> Entry {
    (tag, 4, 1, v.to_le_bytes().to_vec())
}

/// Appends one IFD, its out-of-line values and its strip `data` (tag 273 gets the offset).
fn push_ifd(out: &mut Vec<u8>, mut entries: Vec<Entry>, data: &[u8], last: bool) {
    let extra_off = out.len() + 2 + entries.len() * 12 + 4;
    let mut extra = Vec::new();
    for e in &mut entries {
        if e.3.len() > 4 {
            let off = u32::try_from(extra_off + extra.len()).unwrap();
            extra.extend_from_slice(&e.3);
            e.3 = off.to_le_bytes().to_vec();
        }
    }
    let data_off = extra_off + extra.len();
    let next = if last { 0 } else { data_off + data.len() };
    out.extend_from_slice(&u16::try_from(entries.len()).unwrap().to_le_bytes());
    for (tag, ty, count, mut val) in entries {
        if tag == 273 {
            val = u32::try_from(data_off).unwrap().to_le_bytes().to_vec();
        }
        val.resize(4, 0);
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&val);
    }
    out.extend_from_slice(&u32::try_from(next).unwrap().to_le_bytes());
    out.extend_from_slice(&extra);
    out.extend_from_slice(data);
}

/// Little-endian DNG: a 64×48 Bayer raw in IFD0 (EXIF `orientation`) followed by one IFD per
/// preview. Each preview is `(tiff width, tiff height, bytes)`.
pub fn dng(orientation: u16, previews: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
    dng_tagged(orientation, previews, vec![])
}

/// [`dng`] with `extra` tags added to IFD0.
pub fn dng_tagged(
    orientation: u16,
    previews: &[(u16, u16, Vec<u8>)],
    extra: Vec<Entry>,
) -> Vec<u8> {
    let (w, h) = (64u32, 48u32);
    let raw: Vec<u8> = (0..w * h)
        .flat_map(|i| u16::try_from(i % 4096).unwrap().to_le_bytes())
        .collect();
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    let mut ifd0 = [
        vec![
            long(254, 0),
            long(256, w),
            long(257, h),
            short(258, 16),
            short(259, 1),
            short(262, 32803),
            (271, 2, 8, b"Literaw\0".to_vec()),
            (272, 2, 10, b"Synthetic\0".to_vec()),
            long(273, 0),
            short(274, orientation),
            short(277, 1),
            long(278, h),
            long(279, w * h * 2),
            short(284, 1),
            (33421, 3, 2, vec![2, 0, 2, 0]),
            (33422, 1, 4, vec![0, 1, 1, 2]),
            (50706, 1, 4, vec![1, 4, 0, 0]),
            (50708, 2, 18, b"Literaw Synthetic\0".to_vec()),
        ],
        extra,
    ]
    .concat();
    ifd0.sort_by_key(|e| e.0);
    push_ifd(&mut out, ifd0, &raw, previews.is_empty());
    for (i, (pw, ph, bytes)) in previews.iter().enumerate() {
        push_ifd(
            &mut out,
            vec![
                long(254, 1),
                long(256, u32::from(*pw)),
                long(257, u32::from(*ph)),
                (258, 3, 3, vec![8, 0, 8, 0, 8, 0]),
                short(259, 7),
                short(262, 6),
                long(273, 0),
                short(277, 3),
                long(278, u32::from(*ph)),
                long(279, u32::try_from(bytes.len()).unwrap()),
            ],
            bytes,
            i + 1 == previews.len(),
        );
    }
    out
}
