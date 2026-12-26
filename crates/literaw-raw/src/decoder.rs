//! `RawDecoder` and its LibRaw backend, assembled from the `handle`, `limits`, `cfa`, `color`,
//! `meta` and `preview` parts (SPEC-P01 T-P01-20, plan §2.2).
//!
//! The trait lives here because `literaw-core` depends on this crate, not the other way round.

use std::ffi::CStr;
use std::sync::Arc;
use std::time::Instant;

use literaw_raw_sys as sys;
use tokio_util::sync::CancellationToken;

use crate::cfa::{Cfa, copy_active};
use crate::color::ColorData;
use crate::handle::LibRawHandle;
use crate::limits::{check_dimensions, check_header};
use crate::meta::{ImageMeta, metadata};
use crate::orientation::flip_to_exif;
use crate::preview::{EmbeddedPreview, embedded_preview};
use crate::source::{DecodeLimits, FileKind, RawError, RawSource};

const NAME: &str = "libraw";

#[derive(Debug, Clone)]
pub struct DecodeOptions {
    pub limits: DecodeLimits,
    /// Also read [`ImageMeta`] (without serial numbers).
    pub with_meta: bool,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self {
            limits: DecodeLimits::default(),
            with_meta: true,
        }
    }
}

/// Active-area mosaic and color description of one file (REQ-P01-02).
///
/// shortcut: no `linear` field, DNG `LinearRaw` is rejected as unsupported; add it with REQ-P01-21.
#[derive(Debug, Clone)]
pub struct RawImage {
    /// One `u16` per pixel, stride = `width`.
    pub mosaic: Arc<[u16]>,
    pub width: u32,
    pub height: u32,
    /// Informational; 0 when LibRaw does not report it.
    pub bits_per_sample: u8,
    pub cfa: Cfa,
    pub color: ColorData,
    /// EXIF orientation 1..=8.
    pub orientation: u8,
    /// LibRaw reported data errors but finished unpacking.
    pub partial: bool,
    pub meta: Option<ImageMeta>,
    pub decoder: &'static str,
}

/// RAW decoding backend; usable from many threads (REQ-P01-15).
pub trait RawDecoder: Send + Sync {
    fn name(&self) -> &'static str;
    fn version(&self) -> String;

    /// Full decode of mosaic, color and metadata.
    ///
    /// # Errors
    /// [`RawError`]; see [`LibRawHandle::unpack`].
    fn decode(
        &self,
        src: &RawSource,
        opts: &DecodeOptions,
        cancel: &CancellationToken,
    ) -> Result<RawImage, RawError>;

    /// Metadata only, without unpacking; serial numbers are left out.
    ///
    /// # Errors
    /// [`RawError`] when the file cannot be opened or exceeds a limit.
    fn metadata(&self, src: &RawSource, limits: &DecodeLimits) -> Result<ImageMeta, RawError>;

    /// Embedded JPEG preview, `Ok(None)` when there is no usable one.
    ///
    /// # Errors
    /// [`RawError`] when the file cannot be opened.
    fn embedded_preview(
        &self,
        src: &RawSource,
        max_edge: u32,
        limits: &DecodeLimits,
    ) -> Result<Option<EmbeddedPreview>, RawError>;
}

/// LibRaw backend; every call owns its own handle.
#[derive(Debug, Clone, Copy, Default)]
pub struct LibRawDecoder;

impl RawDecoder for LibRawDecoder {
    fn name(&self) -> &'static str {
        NAME
    }

    fn version(&self) -> String {
        // SAFETY: `libraw_version` returns a static NUL-terminated string.
        let version = unsafe { CStr::from_ptr(sys::libraw_version()) };
        format!("LibRaw {}", version.to_string_lossy())
    }

    fn decode(
        &self,
        src: &RawSource,
        opts: &DecodeOptions,
        cancel: &CancellationToken,
    ) -> Result<RawImage, RawError> {
        let info = src.info();
        let format = if info.ext.is_empty() {
            file_kind_label(info.detected)
        } else {
            info.ext.as_str()
        };
        let span = crate::decode_span(format);
        let _entered = span.enter();
        let started = Instant::now();

        let check_cancel = || {
            if cancel.is_cancelled() {
                Err(RawError::Cancelled)
            } else {
                Ok(())
            }
        };
        check_cancel()?;
        let bytes = src.as_bytes();
        check_header(bytes, &opts.limits)?;
        let mut handle = LibRawHandle::new(&opts.limits, cancel.clone())?;
        handle.open_source(src)?;
        check_sizes(&handle.data().sizes, &opts.limits)?;
        handle.unpack()?;

        let mut image = read_image(&handle)?;
        drop(handle);
        check_cancel()?;
        if opts.with_meta {
            image.meta = Some(self.metadata(src, &opts.limits)?);
            check_cancel()?;
        }
        span.record("ms", started.elapsed().as_secs_f64() * 1000.0);
        span.record(
            "mp",
            f64::from(image.width) * f64::from(image.height) / 1_000_000.0,
        );
        Ok(image)
    }

    fn metadata(&self, src: &RawSource, limits: &DecodeLimits) -> Result<ImageMeta, RawError> {
        metadata(src, limits, false)
    }

    fn embedded_preview(
        &self,
        src: &RawSource,
        max_edge: u32,
        limits: &DecodeLimits,
    ) -> Result<Option<EmbeddedPreview>, RawError> {
        embedded_preview(src, max_edge, limits)
    }
}

fn file_kind_label(kind: FileKind) -> &'static str {
    match kind {
        FileKind::TiffBasedRaw => "raw",
        FileKind::Raf => "raf",
        FileKind::Cr3 => "cr3",
        FileKind::Orf => "orf",
        FileKind::Rw2 => "rw2",
        FileKind::Dng => "dng",
        FileKind::Jpeg => "jpeg",
        FileKind::Png => "png",
        FileKind::Heif => "heif",
        FileKind::Webp => "webp",
        FileKind::Tiff => "tiff",
        FileKind::Unknown => "unknown",
    }
}

fn corrupt(reason: &'static str) -> RawError {
    RawError::Corrupt {
        reason,
        partial: false,
    }
}

/// Limits on the sizes LibRaw reports, before it allocates.
pub(crate) fn check_sizes(
    sizes: &sys::libraw_image_sizes_t,
    limits: &DecodeLimits,
) -> Result<(), RawError> {
    let raw = (u32::from(sizes.raw_width), u32::from(sizes.raw_height));
    let active = (u32::from(sizes.width), u32::from(sizes.height));
    if [raw.0, raw.1, active.0, active.1].contains(&0) {
        return Err(corrupt("no_dimensions"));
    }
    check_dimensions(raw, active, limits)
}

/// Copies everything needed out of an unpacked handle.
fn read_image(handle: &LibRawHandle<'_>) -> Result<RawImage, RawError> {
    let data = handle.data();
    let lr = std::ptr::from_ref(data).cast_mut();
    let color = |row: u32, col: u32| {
        // SAFETY: `lr` is the live handle borrowed above; `libraw_COLOR` only reads its filter
        // tables, and `row`/`col` stay below a few pattern periods.
        unsafe { sys::libraw_COLOR(lr, row.cast_signed(), col.cast_signed()) }
    };
    let unsupported = |reason| RawError::Unsupported {
        make: text(&data.idata.make),
        model: text(&data.idata.model),
        reason,
    };
    let cfa = Cfa::from_layout(data.idata.filters, data.idata.colors, color)
        .ok_or_else(|| unsupported("cfa"))?;

    // `color3_image`/`color4_image`/`float_image` files leave `raw_image` null.
    let raw = data.rawdata.raw_image;
    if raw.is_null() {
        return Err(unsupported("pixel_format"));
    }
    let sizes = &data.sizes;
    let pitch = sizes.raw_pitch as usize;
    if pitch < usize::from(sizes.raw_width) * 2 {
        return Err(corrupt("raw pitch"));
    }
    let len = pitch / 2 * usize::from(sizes.raw_height);
    // SAFETY: after a successful `unpack`, `raw_image` holds `raw_height` rows of `raw_pitch`
    // bytes; it stays valid while `handle` is borrowed.
    let raw = unsafe { std::slice::from_raw_parts(raw, len) };
    let (width, height) = (usize::from(sizes.width), usize::from(sizes.height));
    let mosaic = copy_active(
        raw,
        pitch,
        usize::from(sizes.top_margin),
        usize::from(sizes.left_margin),
        width,
        height,
    )?;

    Ok(RawImage {
        mosaic: mosaic.into(),
        width: u32::from(sizes.width),
        height: u32::from(sizes.height),
        bits_per_sample: u8::try_from(data.color.raw_bps).unwrap_or(0),
        color: ColorData::from_libraw(&data.color, data.idata.dng_version != 0, &cfa, color)?,
        cfa,
        orientation: flip_to_exif(sizes.flip).unwrap_or(1),
        partial: handle.data_errors() > 0,
        meta: None,
        decoder: NAME,
    })
}

/// Make/model: NUL-terminated within a fixed array.
fn text(arr: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = arr
        .iter()
        .map(|&c| c.cast_unsigned())
        .take_while(|&b| b != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}
