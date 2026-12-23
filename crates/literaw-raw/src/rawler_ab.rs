//! Dev-only A/B of LibRaw against `rawler` (SPEC-P01 T-P01-18, REQ-P01-19).
//!
//! `rawler` is LGPL-2.1 and would be linked statically, so it must never ship.

#[cfg(not(debug_assertions))]
compile_error!("feature `rawler` is dev-only (LGPL, static linking): never build it in release");

use rawler::decoders::RawDecodeParams;
use rawler::rawimage::{RawImageData, RawPhotometricInterpretation};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::cfa::{Cfa, copy_active};
use crate::decoder::{DecodeOptions, LibRawDecoder, RawDecoder, RawImage};
use crate::source::RawSource;

/// The properties compared, all relative to the active-area origin.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Black level per CFA position, `period²` values, row-major.
    pub black: Vec<f32>,
    pub white: f32,
    /// [`Cfa::descriptor`] form.
    pub cfa: String,
    pub mosaic: Vec<u16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Diff {
    pub field: &'static str,
    pub libraw: String,
    pub rawler: String,
}

/// One entry of `ab-report.json`.
#[derive(Debug, Clone, Serialize)]
pub struct FileReport {
    pub file: String,
    /// Backends that could not decode the file.
    pub errors: Vec<String>,
    pub diffs: Vec<Diff>,
}

/// Differences between the two backends' frames.
#[must_use]
pub fn diff(libraw: &Frame, other: &Frame) -> Vec<Diff> {
    let mut out = Vec::new();
    let mut push = |field, a: String, b: String| {
        if a != b {
            out.push(Diff {
                field,
                libraw: a,
                rawler: b,
            });
        }
    };
    let size = |f: &Frame| format!("{}x{}", f.width, f.height);
    push("size", size(libraw), size(other));
    push(
        "black",
        format!("{:?}", libraw.black),
        format!("{:?}", other.black),
    );
    push("white", libraw.white.to_string(), other.white.to_string());
    push("cfa", libraw.cfa.clone(), other.cfa.clone());
    if size(libraw) == size(other) {
        let mut differing = libraw
            .mosaic
            .iter()
            .zip(&other.mosaic)
            .enumerate()
            .filter(|(_, (a, b))| a != b);
        if let Some((i, (a, b))) = differing.next() {
            let count = 1 + differing.count();
            let width = (libraw.width as usize).max(1);
            let at = format!(
                "{count} samples differ, first at row {} col {}",
                i / width,
                i % width
            );
            push("mosaic", format!("{at}: {a}"), format!("{at}: {b}"));
        }
    }
    out
}

/// Decodes `src` with both backends and lists what differs.
#[must_use]
pub fn compare_file(file: &str, src: &RawSource) -> FileReport {
    let opts = DecodeOptions {
        with_meta: false,
        ..DecodeOptions::default()
    };
    // LibRaw goes first: its limit checks run before rawler sees the file.
    let libraw = LibRawDecoder
        .decode(src, &opts, &CancellationToken::new())
        .map(|img| libraw_frame(&img))
        .map_err(|e| format!("libraw: {e}"));
    let other = rawler_frame(src.as_bytes()).map_err(|e| format!("rawler: {e}"));
    let mut report = FileReport {
        file: file.to_owned(),
        errors: Vec::new(),
        diffs: Vec::new(),
    };
    match (libraw, other) {
        (Ok(a), Ok(b)) => report.diffs = diff(&a, &b),
        (a, b) => report.errors = [a.err(), b.err()].into_iter().flatten().collect(),
    }
    report
}

fn libraw_frame(img: &RawImage) -> Frame {
    Frame {
        width: img.width,
        height: img.height,
        black: img.color.black_per_cfa.clone(),
        white: img.color.white,
        cfa: img.cfa.descriptor(),
        mosaic: img.mosaic.to_vec(),
    }
}

/// `rawler` anchors its CFA and black pattern at the full sensor, so both are read at the
/// active-area offset. It catches its own decoder panics.
fn rawler_frame(bytes: &[u8]) -> Result<Frame, String> {
    let source = rawler::rawsource::RawSource::new_from_slice(bytes);
    let img = rawler::decode(&source, &RawDecodeParams::default()).map_err(|e| e.to_string())?;
    let RawPhotometricInterpretation::Cfa(config) = &img.photometric else {
        return Err("not a CFA image".to_owned());
    };
    let RawImageData::Integer(data) = &img.data else {
        return Err("float samples".to_owned());
    };
    let (left, top, width, height) = img.active_area.map_or((0, 0, img.width, img.height), |a| {
        (a.p.x, a.p.y, a.d.w, a.d.h)
    });
    let color = |r: usize, c: usize| {
        u8::try_from(config.cfa.color_at(top + r, left + c)).unwrap_or(u8::MAX)
    };
    let cfa = match (config.cfa.width, config.cfa.height) {
        (2, 2) => Cfa::Bayer(std::array::from_fn(|r| {
            std::array::from_fn(|c| color(r, c))
        })),
        (6, 6) => Cfa::XTrans(std::array::from_fn(|r| {
            std::array::from_fn(|c| color(r, c))
        })),
        _ => return Err("unsupported CFA period".to_owned()),
    };
    let black = &img.blacklevel;
    let levels = black.as_vec();
    if img.cpp != 1 || black.cpp != 1 || levels.len() != black.width * black.height {
        return Err("unsupported black pattern".to_owned());
    }
    if levels.is_empty() {
        return Err("no black level".to_owned());
    }
    let period = cfa.period();
    let black = (0..period * period)
        .map(|i| {
            let (r, c) = (top + i / period, left + i % period);
            levels[(r % black.height) * black.width + c % black.width]
        })
        .collect();
    let mosaic =
        copy_active(data, img.width * 2, top, left, width, height).map_err(|e| e.to_string())?;
    Ok(Frame {
        width: u32::try_from(width).map_err(|e| e.to_string())?,
        height: u32::try_from(height).map_err(|e| e.to_string())?,
        black,
        white: *img.whitelevel.as_vec().first().ok_or("no white level")?,
        cfa: cfa.descriptor(),
        mosaic,
    })
}
