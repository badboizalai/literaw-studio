//! SPEC-P08 T-P08-02: parser + writer `.cube` (REQ-P08-01, 02, 14; plan §2.3, §2.10).
//! Clean-room: Adobe Cube LUT Specification 1.0 (2013).
//!
//! Số dòng trong lỗi đếm từ 1; `None` khi lỗi không gắn với một dòng cụ thể (thiếu dữ liệu,
//! thiếu size, tệp quá lớn). `DOMAIN_MIN/MAX` là miền đầu vào của tầng đầu tiên (shaper nếu
//! có, ngược lại LUT 3D); LUT 3D sau shaper chỉ đổi miền bằng `LUT_3D_INPUT_RANGE`.

use std::fmt::Write as _;

use literaw_color::lut::{CubeFile, Lut1d, Lut3d, LutError, LutErrorReason, LutLimits};

use LutErrorReason as Reason;

const UNIT: ([f32; 3], [f32; 3]) = ([0.0; 3], [1.0; 3]);

#[derive(Default)]
struct Header {
    title: Option<String>,
    size1d: Option<u32>,
    size3d: Option<u32>,
    /// (giá trị, số dòng)
    min: Option<([f32; 3], u32)>,
    max: Option<([f32; 3], u32)>,
    range1d: Option<([f32; 2], u32)>,
    range3d: Option<([f32; 2], u32)>,
}

/// Miền của (shaper, LUT 3D).
type Domains = (([f32; 3], [f32; 3]), ([f32; 3], [f32; 3]));

impl Header {
    fn domains(&self) -> Result<Domains, LutError> {
        if self.size1d.is_none() && self.size3d.is_none() {
            return Err(invalid(Reason::MissingSize, None));
        }
        if (self.range1d.is_some() && self.size1d.is_none())
            || (self.range3d.is_some() && self.size3d.is_none())
        {
            return Err(invalid(Reason::MissingSize, None));
        }
        let ordered = |(min, max): ([f32; 3], [f32; 3]), line| {
            if min.iter().zip(max).all(|(a, b)| *a < b) {
                Ok((min, max))
            } else {
                Err(invalid(Reason::BadDomain, Some(line)))
            }
        };
        let range = |r: Option<([f32; 2], u32)>| match r {
            Some(([a, b], line)) => ordered(([a; 3], [b; 3]), line),
            None => Ok(UNIT),
        };
        let (mut shaper, mut lut3d) = (range(self.range1d)?, range(self.range3d)?);
        if self.min.is_some() || self.max.is_some() {
            let min = self.min.unwrap_or((UNIT.0, 0));
            let max = self.max.unwrap_or((UNIT.1, 0));
            let domain = ordered((min.0, max.0), min.1.max(max.1))?;
            if self.size1d.is_some() {
                shaper = domain;
            } else {
                lut3d = domain;
            }
        }
        Ok((shaper, lut3d))
    }

    /// Số dòng dữ liệu phải có.
    fn rows(&self) -> usize {
        let n3 = self.size3d.unwrap_or(0) as usize;
        self.size1d.unwrap_or(0) as usize + n3 * n3 * n3
    }

    fn keyword(&mut self, line: &str, no: u32) -> Result<(), LutError> {
        let mut tokens = line.split_ascii_whitespace();
        let Some(key) = tokens.next() else {
            return Ok(());
        };
        let args: Vec<&str> = tokens.collect();
        let has_domain = self.min.is_some() || self.max.is_some();
        let has_range = self.range1d.is_some() || self.range3d.is_some();
        match key {
            "TITLE" => {
                let rest = line[key.len()..].trim();
                let unquoted = rest.strip_prefix('"').and_then(|r| r.strip_suffix('"'));
                set(&mut self.title, unquoted.unwrap_or(rest).to_owned(), no)
            }
            "LUT_1D_SIZE" => {
                let n = size(&args, LutLimits::MIN_1D, LutLimits::MAX_1D, no)?;
                set(&mut self.size1d, n, no)
            }
            "LUT_3D_SIZE" => {
                let n = size(&args, LutLimits::MIN_3D, LutLimits::MAX_3D, no)?;
                set(&mut self.size3d, n, no)
            }
            "DOMAIN_MIN" | "DOMAIN_MAX" => {
                if has_range {
                    return Err(invalid(Reason::ConflictingDomain, Some(no)));
                }
                let slot = if key == "DOMAIN_MIN" {
                    &mut self.min
                } else {
                    &mut self.max
                };
                set(slot, (numbers(&args, no)?, no), no)
            }
            "LUT_1D_INPUT_RANGE" | "LUT_3D_INPUT_RANGE" => {
                if has_domain {
                    return Err(invalid(Reason::ConflictingDomain, Some(no)));
                }
                let slot = if key == "LUT_1D_INPUT_RANGE" {
                    &mut self.range1d
                } else {
                    &mut self.range3d
                };
                set(slot, (numbers(&args, no)?, no), no)
            }
            _ => Err(invalid(Reason::UnknownKeyword, Some(no))),
        }
    }
}

fn invalid(reason: Reason, line: Option<u32>) -> LutError {
    LutError::Invalid { reason, line }
}

fn set<T>(slot: &mut Option<T>, value: T, no: u32) -> Result<(), LutError> {
    match slot.replace(value) {
        None => Ok(()),
        Some(_) => Err(invalid(Reason::DuplicateKeyword, Some(no))),
    }
}

fn size(args: &[&str], min: u32, max: u32, no: u32) -> Result<u32, LutError> {
    let n: u32 = match args {
        [a] => a.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| invalid(Reason::BadNumber, Some(no)))?;
    if (min..=max).contains(&n) {
        Ok(n)
    } else {
        Err(invalid(Reason::SizeOutOfRange, Some(no)))
    }
}

/// Đúng `N` số hữu hạn.
fn numbers<const N: usize>(args: &[&str], no: u32) -> Result<[f32; N], LutError> {
    let bad = || invalid(Reason::BadNumber, Some(no));
    if args.len() != N {
        return Err(bad());
    }
    let mut out = [0.0_f32; N];
    for (slot, a) in out.iter_mut().zip(args) {
        *slot = a.parse().map_err(|_| bad())?;
        if !slot.is_finite() {
            return Err(invalid(Reason::NonFinite, Some(no)));
        }
    }
    Ok(out)
}

/// Dòng bắt đầu bằng số (kể cả `nan`/`inf`) là dữ liệu; còn lại là từ khóa.
fn is_data(line: &str) -> bool {
    line.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.'))
        || line
            .split_ascii_whitespace()
            .next()
            .is_some_and(|t| t.parse::<f32>().is_ok())
}

/// Parse `.cube` (REQ-P08-01/02): 1D, 3D hoặc shaper 1D + 3D. Không panic.
///
/// # Errors
/// [`LutError::Invalid`] kèm lý do và số dòng khi tệp sai định dạng hoặc vượt giới hạn.
pub fn parse(bytes: &[u8]) -> Result<CubeFile, LutError> {
    if bytes.len() as u64 > LutLimits::MAX_FILE_BYTES {
        return Err(invalid(Reason::TooLarge, None));
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut header = Header::default();
    // Có giá trị từ dòng dữ liệu đầu tiên: header đã đóng và đã kiểm tra.
    let mut domains = None;
    let mut data: Vec<[f32; 3]> = Vec::new();

    for (no, raw) in (1u32..).zip(bytes.split(|b| *b == b'\n')) {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        if raw.len() > LutLimits::MAX_LINE_BYTES {
            return Err(invalid(Reason::LineTooLong, Some(no)));
        }
        let line = String::from_utf8_lossy(raw.trim_ascii());
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !is_data(&line) {
            if domains.is_some() {
                return Err(invalid(Reason::BadNumber, Some(no)));
            }
            header.keyword(&line, no)?;
            continue;
        }
        if domains.is_none() {
            if header.size1d.is_none() && header.size3d.is_none() {
                return Err(invalid(Reason::MissingSize, Some(no)));
            }
            domains = Some(header.domains()?);
            // Kích thước đã qua kiểm tra giới hạn (≤ 65 536 + 129³).
            data.reserve_exact(header.rows());
        }
        let args: Vec<&str> = line.split_ascii_whitespace().collect();
        let row = numbers(&args, no)?;
        if data.len() == header.rows() {
            return Err(invalid(Reason::CountMismatch, Some(no)));
        }
        data.push(row);
    }

    let (shaper, lut3d) = match domains {
        Some(d) => d,
        None => header.domains()?,
    };
    if data.len() != header.rows() {
        return Err(invalid(Reason::CountMismatch, None));
    }
    // Dữ liệu 1D đứng trước dữ liệu 3D.
    let data3d = data.split_off(header.size1d.unwrap_or(0) as usize);
    Ok(CubeFile {
        title: header.title,
        shaper: header.size1d.map(|size| Lut1d {
            size,
            domain_min: shaper.0,
            domain_max: shaper.1,
            data,
        }),
        lut3d: header.size3d.map(|size| Lut3d {
            size,
            domain_min: lut3d.0,
            domain_max: lut3d.1,
            data: data3d,
        }),
    })
}

/// Ghi `.cube` (REQ-P08-14): f32 shortest round-trip (`Display`), LF.
#[must_use]
pub fn write(f: &CubeFile) -> String {
    let mut out = String::new();
    // Ghi vào `String` không bao giờ lỗi nên bỏ qua `fmt::Result`.
    if let Some(title) = &f.title {
        let _ = writeln!(out, "TITLE \"{}\"", title.replace(['\r', '\n'], " "));
    }
    let shaper = f.shaper.as_ref().map(|l| (l.domain_min, l.domain_max));
    let lut3d = f.lut3d.as_ref().map(|l| (l.domain_min, l.domain_max));
    if let Some(l) = &f.shaper {
        let _ = writeln!(out, "LUT_1D_SIZE {}", l.size);
    }
    if let Some(l) = &f.lut3d {
        let _ = writeln!(out, "LUT_3D_SIZE {}", l.size);
    }
    if shaper.is_some() && lut3d.is_some_and(|d| d != UNIT) {
        // Sau shaper, miền 3D chỉ viết được bằng INPUT_RANGE (đồng nhất 3 kênh, như parser tạo ra).
        for (key, domain) in [("1D", shaper), ("3D", lut3d)] {
            if let Some(([lo, ..], [hi, ..])) = domain.filter(|d| *d != UNIT) {
                let _ = writeln!(out, "LUT_{key}_INPUT_RANGE {lo} {hi}");
            }
        }
    } else if let Some(([r0, g0, b0], [r1, g1, b1])) = shaper.or(lut3d).filter(|d| *d != UNIT) {
        let _ = writeln!(out, "DOMAIN_MIN {r0} {g0} {b0}");
        let _ = writeln!(out, "DOMAIN_MAX {r1} {g1} {b1}");
    }
    let shaper_rows = f.shaper.iter().flat_map(|l| &l.data);
    for [r, g, b] in shaper_rows.chain(f.lut3d.iter().flat_map(|l| &l.data)) {
        let _ = writeln!(out, "{r} {g} {b}");
    }
    out
}
