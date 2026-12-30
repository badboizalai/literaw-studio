//! What the export dialog shows before a job starts: size and time (REQ-P12-26) and the name of
//! the first file (REQ-P12-25).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, UNIX_EPOCH};

use literaw_color::icc::{TargetKind, icc_bytes_for};
use literaw_io::export::encode::jpeg::JpegEncoder;
use literaw_io::export::encode::png::PngEncoder;
use literaw_io::export::encode::tiff::TiffEncoder;
use literaw_io::export::encode::{Encoder, RowInfo};
use literaw_io::export::metadata::{EncodedMetadata, read_exif};
use literaw_io::export::{
    Bits, ColorSpace, Destination, ExportSettings, Format, NameContext, NameGenerator, Resolution,
    TiffCompression, Violation, output_size, validate,
};
use literaw_io::sidecar::{load, sidecar_path};
use serde::Serialize;
use specta::Type;

use super::pause::LowSpace;
use crate::ipc::error::{ErrorCode, IpcError};

/// Trial encodes per request; the rest of a larger selection counts as their average.
const MAX_SAMPLES: usize = 4;

// shortcut: decode + render and disk speeds are the Tier B figures of spec §5, only the encoder
// is measured on this machine; replace them with the times of finished jobs (T-P12-11).
const RENDER_S_PER_MP: f64 = 0.085;
const DISK_BYTES_PER_S: f64 = 250e6;

/// The settled L3 render of an image.
pub struct EstimateSample {
    /// Full-resolution size after crop.
    pub full: (u32, u32),
    pub width: u32,
    pub height: u32,
    /// Interleaved RGB with the output transfer curve applied.
    pub rgb: Vec<u16>,
}

/// Tauri state the renderer publishes into, by image id.
///
/// shortcut: nothing publishes yet (no node pipeline behind a session, T-P11-15), so the app
/// answers `E_INVALID_STATE` and the dialog shows no estimate.
#[derive(Default)]
pub struct EstimateSamples(Mutex<BTreeMap<String, Arc<EstimateSample>>>);

impl EstimateSamples {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Arc<EstimateSample>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn publish(&self, image_id: &str, sample: Arc<EstimateSample>) {
        self.lock().insert(image_id.to_owned(), sample);
    }

    pub fn remove(&self, image_id: &str) {
        self.lock().remove(image_id);
    }

    /// Samples of the first few of `image_ids` that have one.
    ///
    /// # Errors
    /// `E_INVALID_STATE` if none of them has been rendered.
    pub fn pick(&self, image_ids: &[String]) -> Result<Vec<Arc<EstimateSample>>, IpcError> {
        let samples = self.lock();
        let picked: Vec<_> = image_ids
            .iter()
            .filter_map(|id| samples.get(id).cloned())
            .take(MAX_SAMPLES)
            .collect();
        if picked.is_empty() {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        Ok(picked)
    }
}

/// Response of `exp_estimate`, for the whole selection.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportEstimate {
    pub bytes: f64,
    pub seconds: f64,
    /// Set when the destination may be too small (REQ-P12-18).
    pub low_space: Option<LowSpace>,
}

/// Response of `exp_preview_name`: a file name, never a path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PreviewName {
    pub name: String,
}

/// Size and time of exporting `count` images that look like `samples`.
///
/// # Errors
/// `E_INVALID_ARG{path, reason}` for bad settings; `E_UNKNOWN` if a trial encode fails.
pub fn estimate(
    samples: &[Arc<EstimateSample>],
    count: usize,
    s: &ExportSettings,
) -> Result<ExportEstimate, IpcError> {
    check(s)?;
    let icc = if s.embed_icc {
        icc_bytes_for(target(s.color_space))
            .map_err(|_| unknown("icc"))?
            .len()
    } else {
        0
    };
    // In parallel: the dialog wants the answer within 300 ms of a change (REQ-P12-25).
    let parts: Vec<_> = std::thread::scope(|scope| {
        let runs: Vec<_> = samples
            .iter()
            .map(|sample| scope.spawn(move || one_image(sample, icc, s)))
            .collect();
        runs.into_iter()
            .map(|run| run.join().unwrap_or_else(|_| Err(unknown("panic"))))
            .collect::<Result<_, _>>()
    })?;
    let bytes: f64 = parts.iter().map(|p| p.0).sum();
    let seconds: f64 = parts.iter().map(|p| p.1).sum();
    let scale = to_f64(count) / to_f64(samples.len().max(1));
    Ok(ExportEstimate {
        bytes: bytes * scale,
        seconds: seconds * scale,
        low_space: None,
    })
}

/// `(file bytes, seconds)` of one image.
fn one_image(
    sample: &EstimateSample,
    icc: usize,
    s: &ExportSettings,
) -> Result<(f64, f64), IpcError> {
    let source_px = f64::from(sample.full.0) * f64::from(sample.full.1);
    let (w, h) = output_size(sample.full.0, sample.full.1, &s.resize);
    let (len, encode_s) = payload(sample, f64::from(w) * f64::from(h), s)?;
    let bytes = len + to_f64(icc);
    let seconds = source_px / 1e6 * RENDER_S_PER_MP + encode_s + bytes / DISK_BYTES_PER_S;
    Ok((bytes, seconds))
}

/// `(bytes, encode seconds)` for an output of `pixels` pixels.
///
/// A photo looks much the same one octave finer, only with less contrast between neighbouring
/// pixels. That loss is measured on the sample (against half its size) and applied to it for every
/// octave up to the output size, so the trial encode sees the detail one output pixel has.
fn payload(
    sample: &EstimateSample,
    pixels: f64,
    s: &ExportSettings,
) -> Result<(f64, f64), IpcError> {
    let raw = pixels * 3.0 * f64::from(bits(&s.format) / 8);
    if let Format::Tiff {
        compression: TiffCompression::None,
        ..
    } = s.format
    {
        return Ok((raw, 0.0));
    }
    let area = f64::from(sample.width) * f64::from(sample.height);
    let (half_w, half) = halve(sample);
    let coarse = detail(half_w, &half);
    let per_octave = if coarse > 0.0 {
        detail(sample.width as usize, &sample.rgb) / coarse
    } else {
        1.0
    };
    let octaves = (pixels / area).log2() / 2.0;
    let rgb = scale_contrast(&sample.rgb, per_octave.powf(octaves));
    let (len, spent) = encoded_len(sample.width, sample.height, &rgb, s)?;
    // Headers and tables do not grow with the image; one black pixel is little else.
    let (header, _) = encoded_len(1, 1, &[0; 3], s)?;
    let scale = pixels / area;
    let size = header + (len - header).max(0.0) * scale;
    Ok((size.min(raw), spent * scale))
}

/// Encodes with the export encoder and returns `(file size, seconds)`.
fn encoded_len(w: u32, h: u32, rgb: &[u16], s: &ExportSettings) -> Result<(f64, f64), IpcError> {
    match s.format {
        Format::Jpeg { .. } => trial::<JpegEncoder>(w, h, rgb, s),
        Format::Tiff { .. } => trial::<TiffEncoder>(w, h, rgb, s),
        Format::Png { .. } => trial::<PngEncoder>(w, h, rgb, s),
        // `check` refuses AVIF until T-P12-13 brings its encoder.
        Format::Avif { .. } => Err(unknown("avif")),
    }
}

/// The encoders only write files, so the trial goes to the temp directory and is deleted.
fn trial<E: Encoder>(
    w: u32,
    h: u32,
    rgb: &[u16],
    s: &ExportSettings,
) -> Result<(f64, f64), IpcError> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let bits = bits(&s.format);
    let rows: Vec<u8> = if bits == 16 {
        rgb.iter().flat_map(|v| v.to_le_bytes()).collect()
    } else {
        rgb.iter().map(|v| v.to_be_bytes()[0]).collect()
    };
    let name = format!(
        "literaw-estimate-{}-{}.{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        extension(&s.format)
    );
    let started = Instant::now();
    let no_meta = EncodedMetadata::default();
    let mut encoder = E::new_temp(&std::env::temp_dir(), &name, s, &[], &no_meta)
        .map_err(|e| unknown(&e.to_string()))?;
    let info = RowInfo {
        width: w,
        height: h,
        channels: 3,
        bits,
    };
    encoder
        .begin(info)
        .and_then(|()| encoder.push_band(0, h, &rows))
        .and_then(|()| encoder.finish())
        .map_err(|e| unknown(&e.to_string()))?;
    let spent = started.elapsed().as_secs_f64();
    let file = encoder.commit(true).map_err(|e| unknown(&e.to_string()))?;
    let len = std::fs::metadata(&file).map(|m| m.len());
    let _ = std::fs::remove_file(&file);
    let len = len.map_err(|e| unknown(&e.kind().to_string()))?;
    Ok((to_f64(usize::try_from(len).unwrap_or(usize::MAX)), spent))
}

/// 2 × 2 box filter; returns the new width. An odd last row or column is dropped.
fn halve(s: &EstimateSample) -> (usize, Vec<u16>) {
    let stride = s.width as usize * 3;
    let (w, h) = (s.width as usize / 2, s.height as usize / 2);
    let mut out = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for at in (0..w).flat_map(|x| (0..3).map(move |c| 2 * y * stride + 6 * x + c)) {
            let sum: u32 = [at, at + 3, at + stride, at + stride + 3]
                .iter()
                .map(|i| u32::from(s.rgb.get(*i).copied().unwrap_or_default()))
                .sum();
            out.push(u16::try_from(sum / 4).unwrap_or(u16::MAX));
        }
    }
    (w, out)
}

/// Mean absolute difference between neighbouring pixels.
fn detail(w: usize, rgb: &[u16]) -> f64 {
    let (mut sum, mut n) = (0.0, 0_usize);
    for (y, row) in rgb.chunks_exact((w * 3).max(1)).enumerate() {
        let below = rgb.get((y + 1) * w * 3..).unwrap_or_default();
        for (a, b) in (row.iter().zip(row.iter().skip(3))).chain(row.iter().zip(below)) {
            sum += f64::from(a.abs_diff(*b));
            n += 1;
        }
    }
    sum / to_f64(n.max(1))
}

/// Scales the contrast around the mean of each channel.
fn scale_contrast(rgb: &[u16], gain: f64) -> Vec<u16> {
    let mean = [0, 1, 2].map(|c| {
        let sum: f64 = rgb.iter().skip(c).step_by(3).map(|v| f64::from(*v)).sum();
        sum / to_f64((rgb.len() / 3).max(1))
    });
    rgb.iter()
        .zip(mean.iter().cycle())
        .map(|(v, m)| {
            let scaled = m + (f64::from(*v) - m) * gain;
            // In range after the clamp.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let scaled = scaled.round().clamp(0.0, 65535.0) as u16;
            scaled
        })
        .collect()
}

/// Name of the file `image` would be exported to as the first of a job.
///
/// # Errors
/// `E_INVALID_ARG{path, reason}` for bad settings, a destination that cannot be listed, or a path
/// that is too long.
pub fn preview_name(image: &Path, s: &ExportSettings) -> Result<PreviewName, IpcError> {
    check(s)?;
    let source_dir = image.parent().unwrap_or(Path::new(""));
    let dir = match &s.destination {
        Destination::Folder { path } => PathBuf::from(path),
        Destination::SameAsSource => source_dir.to_path_buf(),
        Destination::Subfolder { name } => source_dir.join(name),
    };
    let ext = extension(&s.format);
    // shortcut: EXIF dates are already local, but the mtime fallback is shown in UTC; pass the
    // machine's UTC offset once the export job (T-P12-11) brings one.
    let mut names = NameGenerator::new(|_| 0);
    let stem = names
        .render(&s.filename_template, &name_context(image, s), &dir, ext)
        .map_err(|v| invalid(&v))?;
    let resolved = names
        .resolve(&dir, &stem, ext, s.overwrite)
        .map_err(|v| invalid(&v))?;
    let name = match resolved {
        Resolution::Use(name) | Resolution::Ask { candidate: name } => name,
        Resolution::Skip => format!("{stem}.{ext}"),
    };
    Ok(PreviewName { name })
}

/// Opens the source or its sidecar only for the tokens in use: this runs while the user types.
fn name_context(image: &Path, s: &ExportSettings) -> NameContext {
    let uses = |token: &str| s.filename_template.contains(token);
    let exif = if uses("{date") || uses("{camera}") {
        std::fs::read(image)
            .ok()
            .and_then(|bytes| read_exif(&bytes).ok())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let text = |tag: &str| {
        let field = exif.iter().find(|f| f.tag.to_string() == tag)?;
        let shown = field.display_value().to_string();
        Some(shown.trim_matches('"').to_owned())
    };
    let sidecar = if uses("{rating}") {
        load(&sidecar_path(image), "", 0).ok().flatten()
    } else {
        None
    };
    let mtime_ms = std::fs::metadata(image)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_millis()).ok());
    NameContext {
        original_stem: image
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default(),
        capture_time_ms: text("DateTimeOriginal").and_then(|t| wall_clock_ms(&t)),
        mtime_ms: mtime_ms.unwrap_or_default(),
        seq: 1,
        camera: text("Model"),
        preset: s.preset_id.clone(),
        rating: sidecar.and_then(|l| l.doc.meta.rating).unwrap_or_default(),
    }
}

/// `yyyy-MM-dd HH:mm:ss` as if it were UTC.
fn wall_clock_ms(text: &str) -> Option<i64> {
    let mut parts = text
        .split(|c: char| !c.is_ascii_digit())
        .map(|p| p.parse::<i64>().ok());
    let mut next = || parts.next().flatten();
    let (y, m, d) = (next()?, next()?, next()?);
    let (hour, min, sec) = (next()?, next()?, next()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Civil date to days since 1970 (H. Hinnant, `days_from_civil`).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some((((days * 24 + hour) * 60 + min) * 60 + sec) * 1000)
}

/// The settings schema and rules, and a folder that does not depend on the working directory.
fn check(s: &ExportSettings) -> Result<(), IpcError> {
    validate(s, false)
        .map_err(|found| found.first().map_or_else(|| unknown("settings"), invalid))?;
    if let Destination::Folder { path } = &s.destination
        && !Path::new(path).is_absolute()
    {
        return Err(invalid(&Violation {
            path: "/destination/path".into(),
            reason: "not_absolute",
        }));
    }
    Ok(())
}

fn invalid(v: &Violation) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg)
        .with_param("path", v.path.as_str())
        .with_param("reason", v.reason)
}

/// `reason` holds no path: encoder errors carry only the error kind (DEC-025).
fn unknown(reason: &str) -> IpcError {
    tracing::warn!(reason, "export estimate failed");
    IpcError::new(ErrorCode::Unknown)
}

fn target(space: ColorSpace) -> TargetKind {
    match space {
        ColorSpace::Srgb => TargetKind::Srgb,
        ColorSpace::DisplayP3 => TargetKind::DisplayP3,
        ColorSpace::AdobeRgb => TargetKind::AdobeRgbCompatible,
        ColorSpace::Rec2020 => TargetKind::Rec2020,
    }
}

fn bits(format: &Format) -> u8 {
    match format {
        Format::Tiff {
            bits: Bits::B16, ..
        }
        | Format::Png { bits: Bits::B16 } => 16,
        _ => 8,
    }
}

fn extension(format: &Format) -> &'static str {
    match format {
        Format::Jpeg { .. } => "jpg",
        Format::Tiff { .. } => "tif",
        Format::Png { .. } => "png",
        Format::Avif { .. } => "avif",
    }
}

/// Counts and file sizes, far below 2^53.
#[allow(clippy::cast_precision_loss)]
fn to_f64(n: usize) -> f64 {
    n as f64
}
