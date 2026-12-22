//! Codec nét `lrs1` + raster `zst1` (REQ-M01-17/18, contracts/stroke-encoding.md).
//!
//! Bộ giải mã chặt: chỉ nhận dạng chuẩn tắc (varint ngắn nhất, base64url không đệm, bit đệm = 0)
//! để `encode(decode(s)) == s` byte-identical.
#![forbid(unsafe_code)]
// Ép kiểu có chủ đích: mọi giá trị đã kẹp/kiểm khoảng (u16/u8 lượng tử, varint ≤ 5 byte, n ≤ 4096).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::many_single_char_names,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::needless_range_loop
)]

const PREFIX: &str = "lrs1:";
const RASTER_PREFIX: &str = "zst1:";
/// Số điểm tối đa của một nét.
pub const MAX_POINTS: usize = 4096;
/// Dung sai RDP (px L0, khung O).
pub const RDP_TOLERANCE_PX: f32 = 0.25;
/// Ngưỡng Δpressure giữ điểm (8/255).
const PRESSURE_KEEP: u8 = 8;
/// Cạnh dài tối đa của raster gộp nét.
pub const RASTER_MAX_EDGE: u32 = 2048;
/// Số pixel tối đa khi giải nén.
pub const RASTER_MAX_PIXELS: usize = 4_194_304;
/// Tỉ lệ nén tối đa chấp nhận (1:1000).
const RASTER_MAX_RATIO: usize = 1000;
const ZSTD_LEVEL: i32 = 9;

/// Lỗi codec; qua IPC ánh xạ thành `E_INVALID_ARG{reason:'stroke_decode'}`.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StrokeCodecError {
    #[error("thiếu tiền tố `lrs1:`/`zst1:`")]
    Prefix,
    #[error("base64url không hợp lệ")]
    Base64,
    #[error("bit dự trữ trong flags khác 0")]
    ReservedFlags,
    #[error("số điểm {0} ngoài [1, 4096]")]
    PointCount(usize),
    #[error("varint sai (tràn, cụt hoặc không ngắn nhất)")]
    Varint,
    #[error("toạ độ ngoài u16 khi cộng dồn delta")]
    Overflow,
    #[error("payload cụt")]
    Truncated,
    #[error("payload thừa byte")]
    TrailingBytes,
    #[error("kích thước raster không hợp lệ")]
    RasterSize,
    #[error("zstd không hợp lệ hoặc vượt giới hạn giải nén")]
    Zstd,
}

/// Điểm đã lượng tử: `x/y = round(u·65535)`, `p = round(pressure·255)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QPoint {
    pub x: u16,
    pub y: u16,
    pub p: u8,
}

/// Điểm thô ở khung O (`u` ∈ [0,1]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokePoint {
    pub u: [f32; 2],
    pub pressure: f32,
}

/// Kết quả giải mã.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub has_pressure: bool,
    pub points: Vec<QPoint>,
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// base64url không đệm.
pub fn b64url_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..=c.len() {
            out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// base64url không đệm, chuẩn tắc (từ chối `=`, độ dài lẻ 1 mod 4, bit đệm ≠ 0).
pub fn b64url_decode(s: &str) -> Result<Vec<u8>, StrokeCodecError> {
    if s.len() % 4 == 1 {
        return Err(StrokeCodecError::Base64);
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for ch in s.bytes() {
        let v = B64
            .iter()
            .position(|&b| b == ch)
            .ok_or(StrokeCodecError::Base64)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    if acc != 0 {
        return Err(StrokeCodecError::Base64);
    }
    Ok(out)
}

fn put_varint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7F) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn get_varint(b: &[u8], pos: &mut usize) -> Result<u32, StrokeCodecError> {
    let mut v = 0u64;
    for i in 0..5 {
        let byte = *b.get(*pos).ok_or(StrokeCodecError::Truncated)?;
        *pos += 1;
        v |= u64::from(byte & 0x7F) << (7 * i);
        if byte & 0x80 == 0 {
            // Dạng ngắn nhất: byte cuối không được bằng 0 trừ khi là byte duy nhất.
            if (byte == 0 && i > 0) || v > u64::from(u32::MAX) {
                return Err(StrokeCodecError::Varint);
            }
            return Ok(v as u32);
        }
    }
    Err(StrokeCodecError::Varint)
}

fn zigzag(d: i32) -> u32 {
    ((d << 1) ^ (d >> 31)) as u32
}

fn unzigzag(z: u32) -> i32 {
    ((z >> 1) as i32) ^ -((z & 1) as i32)
}

/// Mã hóa điểm đã lượng tử (không RDP). `has_pressure=false` ⇒ bỏ byte `p`.
pub fn encode_quantized(pts: &[QPoint], has_pressure: bool) -> Result<String, StrokeCodecError> {
    if pts.is_empty() || pts.len() > MAX_POINTS {
        return Err(StrokeCodecError::PointCount(pts.len()));
    }
    let mut b = vec![u8::from(has_pressure)];
    put_varint(&mut b, pts.len() as u32);
    let mut prev = QPoint { x: 0, y: 0, p: 0 };
    for (k, q) in pts.iter().enumerate() {
        if k == 0 {
            b.extend_from_slice(&q.x.to_le_bytes());
            b.extend_from_slice(&q.y.to_le_bytes());
        } else {
            put_varint(&mut b, zigzag(i32::from(q.x) - i32::from(prev.x)));
            put_varint(&mut b, zigzag(i32::from(q.y) - i32::from(prev.y)));
        }
        if has_pressure {
            b.push(q.p);
        }
        prev = *q;
    }
    Ok(format!("{PREFIX}{}", b64url_encode(&b)))
}

/// RDP (dung sai 0,25 px) + lượng tử + mã hóa. `l0` = kích thước L0 khung O (px).
pub fn encode(
    pts: &[StrokePoint],
    has_pressure: bool,
    l0: (f32, f32),
) -> Result<String, StrokeCodecError> {
    let q: Vec<QPoint> = pts
        .iter()
        .map(|s| QPoint {
            x: (s.u[0].clamp(0.0, 1.0) * 65535.0).round() as u16,
            y: (s.u[1].clamp(0.0, 1.0) * 65535.0).round() as u16,
            p: if has_pressure {
                (s.pressure.clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                255
            },
        })
        .collect();
    let keep = rdp(&q, has_pressure, l0);
    let kept: Vec<QPoint> = q
        .iter()
        .zip(&keep)
        .filter(|&(_, &k)| k)
        .map(|(p, _)| *p)
        .collect();
    encode_quantized(&kept, has_pressure)
}

/// Đánh dấu điểm giữ lại: đầu/cuối, điểm Δpressure > 8/255, và điểm lệch > dung sai (iterative).
fn rdp(q: &[QPoint], has_pressure: bool, l0: (f32, f32)) -> Vec<bool> {
    let n = q.len();
    let mut keep = vec![false; n];
    if n == 0 {
        return keep;
    }
    keep[0] = true;
    keep[n - 1] = true;
    if has_pressure {
        for k in 1..n {
            if q[k].p.abs_diff(q[k - 1].p) > PRESSURE_KEEP {
                keep[k] = true;
                keep[k - 1] = true;
            }
        }
    }
    let px = |p: &QPoint| {
        (
            f32::from(p.x) / 65535.0 * l0.0,
            f32::from(p.y) / 65535.0 * l0.1,
        )
    };
    // Mỗi đoạn giữa hai điểm giữ liên tiếp được RDP riêng.
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut last = 0;
    for k in 1..n {
        if keep[k] {
            stack.push((last, k));
            last = k;
        }
    }
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (ax, ay) = px(&q[a]);
        let (bx, by) = px(&q[b]);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        let (mut far, mut dmax) = (0, -1.0f32);
        for (k, p) in q.iter().enumerate().take(b).skip(a + 1) {
            let (x, y) = px(p);
            let d = if len2 == 0.0 {
                ((x - ax).powi(2) + (y - ay).powi(2)).sqrt()
            } else {
                ((x - ax) * dy - (y - ay) * dx).abs() / len2.sqrt()
            };
            if d > dmax {
                dmax = d;
                far = k;
            }
        }
        if dmax > RDP_TOLERANCE_PX {
            keep[far] = true;
            stack.push((a, far));
            stack.push((far, b));
        }
    }
    keep
}

/// Giải mã `lrs1:` chặt chẽ; không panic với mọi đầu vào.
pub fn decode(s: &str) -> Result<Decoded, StrokeCodecError> {
    let b = b64url_decode(s.strip_prefix(PREFIX).ok_or(StrokeCodecError::Prefix)?)?;
    let flags = *b.first().ok_or(StrokeCodecError::Truncated)?;
    if flags & !1 != 0 {
        return Err(StrokeCodecError::ReservedFlags);
    }
    let has_pressure = flags == 1;
    let mut pos = 1;
    let n = get_varint(&b, &mut pos)? as usize;
    if n == 0 || n > MAX_POINTS {
        return Err(StrokeCodecError::PointCount(n));
    }
    let mut points = Vec::with_capacity(n);
    let (mut x, mut y) = (0i32, 0i32);
    for k in 0..n {
        if k == 0 {
            let head = b.get(pos..pos + 4).ok_or(StrokeCodecError::Truncated)?;
            x = i32::from(u16::from_le_bytes([head[0], head[1]]));
            y = i32::from(u16::from_le_bytes([head[2], head[3]]));
            pos += 4;
        } else {
            // zigzag u32 ≤ 2^32−1 → |delta| ≤ 2^31; i64 để không tràn khi cộng.
            let dx = i64::from(unzigzag(get_varint(&b, &mut pos)?));
            let dy = i64::from(unzigzag(get_varint(&b, &mut pos)?));
            let (nx, ny) = (i64::from(x) + dx, i64::from(y) + dy);
            if !(0..=65535).contains(&nx) || !(0..=65535).contains(&ny) {
                return Err(StrokeCodecError::Overflow);
            }
            (x, y) = (nx as i32, ny as i32);
        }
        let p = if has_pressure {
            let v = *b.get(pos).ok_or(StrokeCodecError::Truncated)?;
            pos += 1;
            v
        } else {
            255
        };
        points.push(QPoint {
            x: x as u16,
            y: y as u16,
            p,
        });
    }
    if pos != b.len() {
        return Err(StrokeCodecError::TrailingBytes);
    }
    Ok(Decoded {
        has_pressure,
        points,
    })
}

fn check_raster_dims(w: u32, h: u32) -> Result<usize, StrokeCodecError> {
    let px = w as usize * h as usize;
    if w == 0 || h == 0 || w.max(h) > RASTER_MAX_EDGE || px > RASTER_MAX_PIXELS {
        return Err(StrokeCodecError::RasterSize);
    }
    Ok(px)
}

/// `"zst1:" + base64url(zstd(level 9, R8 hàng-trước))`.
pub fn encode_raster(w: u32, h: u32, r8: &[u8]) -> Result<String, StrokeCodecError> {
    if check_raster_dims(w, h)? != r8.len() {
        return Err(StrokeCodecError::RasterSize);
    }
    let z = zstd::bulk::compress(r8, ZSTD_LEVEL).map_err(|_| StrokeCodecError::Zstd)?;
    Ok(format!("{RASTER_PREFIX}{}", b64url_encode(&z)))
}

/// Giải nén có giới hạn: đầu ra tối đa W·H byte (≤ 4 194 304), tỉ lệ nén ≤ 1:1000, đúng W·H byte.
pub fn decode_raster(w: u32, h: u32, s: &str) -> Result<Vec<u8>, StrokeCodecError> {
    let px = check_raster_dims(w, h)?;
    let z = b64url_decode(
        s.strip_prefix(RASTER_PREFIX)
            .ok_or(StrokeCodecError::Prefix)?,
    )?;
    if z.is_empty() || px > z.len() * RASTER_MAX_RATIO {
        return Err(StrokeCodecError::Zstd);
    }
    let out = zstd::bulk::decompress(&z, px).map_err(|_| StrokeCodecError::Zstd)?;
    if out.len() != px {
        return Err(StrokeCodecError::RasterSize);
    }
    Ok(out)
}
