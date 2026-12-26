//! Dev-only oracle (SPEC-P03 T-P03-20, Q-P03-03/08): LibRaw `dcraw_process` against the LiteRAW
//! CPU demosaicers on the same file. Report only, never a gate, never shipped.

use std::fmt::Write as _;
use std::path::Path;

use literaw_color::measure::{DeStats, image_stats, xyz_to_lab};
use literaw_color::primaries::{D65_XY, mat_inv, mat_vec};
use literaw_core::nodes::demosaic::finalize_px;
use literaw_core::nodes::demosaic::hq::hq_cpu;
use literaw_core::nodes::demosaic::markesteijn::{markesteijn1_cpu, markesteijn3_cpu};
use literaw_core::nodes::demosaic::normalize::{NormMosaic, RawMosaic, normalize_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::rcd::rcd_cpu;
use literaw_core::nodes::demosaic::tile::Roi;
use literaw_raw::{DecodeOptions, LibRawDecoder, RawDecoder, RawImage, RawSource};
use literaw_testkit::demosaic_metrics::cpsnr;
use tokio_util::sync::CancellationToken;

mod libraw;

/// Largest centre crop compared (≈ 2 MP, as AC-P03-05).
const CROP: (u32, u32) = (1728, 1152);
/// Border ignored by every metric (AC-P03-03).
const BORDER: u32 = 16;

#[derive(Debug, thiserror::Error)]
pub enum OracleError {
    #[error(transparent)]
    Raw(#[from] literaw_raw::RawError),
    #[error("LibRaw {0} failed with code {1}")]
    LibRaw(&'static str, i32),
    #[error("{0}")]
    Unsupported(&'static str),
}

/// One LiteRAW algorithm against LibRaw.
#[derive(Debug)]
pub struct Row {
    pub algo: &'static str,
    pub psnr_db: f64,
    /// `None` when the file has no camera matrix.
    pub de: Option<DeStats>,
    /// Per-channel gain fitted LibRaw → LiteRAW.
    pub gain: [f64; 3],
    pub pixels: usize,
}

type Rgb = [f32; 3];
type Demosaic = fn(&NormMosaic<'_>) -> Option<Vec<Rgb>>;

/// Demosaics `path` with LibRaw and with each LiteRAW algorithm of its CFA.
///
/// # Errors
/// When the file cannot be decoded or processed by either side.
pub fn compare(path: &Path) -> Result<Vec<Row>, OracleError> {
    let opts = DecodeOptions::default();
    let src = RawSource::open(path, &opts.limits, &CancellationToken::new())?;
    let raw = LibRawDecoder.decode(&src, &opts, &CancellationToken::new())?;
    let (cfa, algos): (Cfa, [(&'static str, Demosaic); 2]) = match raw.cfa {
        literaw_raw::Cfa::Bayer(m) => (
            Cfa::Bayer(m),
            [("rcd", |m| rcd_cpu(m).ok()), ("hq", |m| hq_cpu(m).ok())],
        ),
        literaw_raw::Cfa::XTrans(m) => (
            Cfa::XTrans(m),
            [
                ("markesteijn1", |m| markesteijn1_cpu(m).ok()),
                ("markesteijn3", |m| markesteijn3_cpu(m).ok()),
            ],
        ),
        literaw_raw::Cfa::None => {
            return Err(OracleError::Unsupported("CFA is neither Bayer nor X-Trans"));
        }
    };

    // Centre crop, aligned to both CFA periods.
    let (w, h) = (raw.width.min(CROP.0), raw.height.min(CROP.1));
    if w <= 2 * BORDER || h <= 2 * BORDER {
        return Err(OracleError::Unsupported("image smaller than the border"));
    }
    let roi = Roi {
        x: (raw.width - w) / 2 / 6 * 6,
        y: (raw.height - h) / 2 / 6 * 6,
        w,
        h,
    };
    let reference = libraw::demosaic(src.as_bytes(), &raw, roi)?;

    let wb = raw.color.wb_as_shot;
    let norm = normalize_cpu(
        &RawMosaic {
            mosaic: &raw.mosaic,
            width: raw.width,
            height: raw.height,
            cfa: &cfa,
            black_per_cfa: &raw.color.black_per_cfa,
            white: raw.color.white,
            wb_ref: wb,
        },
        roi,
    )
    .map_err(|_| OracleError::Unsupported("normalize failed"))?;
    let cfa = cfa.shifted(roi.y, roi.x);
    let mosaic = NormMosaic {
        data: &norm,
        width: w,
        height: h,
        cfa: &cfa,
        wb_ref: wb,
    };

    algos
        .into_iter()
        .map(|(algo, run)| {
            let rgb = run(&mosaic).ok_or(OracleError::Unsupported("demosaic failed"))?;
            measure(algo, &rgb, &reference, &mosaic, &raw)
        })
        .collect()
}

/// Metrics over the unclipped pixels inside the border.
fn measure(
    algo: &'static str,
    rgb: &[Rgb],
    reference: &[Rgb],
    m: &NormMosaic<'_>,
    raw: &RawImage,
) -> Result<Row, OracleError> {
    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
    for y in BORDER..m.height - BORDER {
        for x in BORDER..m.width - BORDER {
            let i = (y * m.width + x) as usize;
            let px = finalize_px(rgb[i], m, x.cast_signed() - 1, y.cast_signed() - 1, 3);
            // A = clip bitmask: clipped pixels say nothing about the demosaicer.
            if px[3] == 0.0 {
                ours.push([px[0], px[1], px[2]]);
                theirs.push(reference[i]);
            }
        }
    }
    if ours.is_empty() {
        return Err(OracleError::Unsupported("every pixel is clipped"));
    }
    // Least squares, so black/white/WB scaling differences do not count.
    let gain: [f64; 3] = std::array::from_fn(|c| {
        let (mut num, mut den) = (0.0, 0.0);
        for (a, b) in theirs.iter().zip(&ours) {
            num += f64::from(a[c]) * f64::from(b[c]);
            den += f64::from(a[c]).powi(2);
        }
        if den > 0.0 { num / den } else { 1.0 }
    });
    for p in &mut theirs {
        #[allow(clippy::cast_possible_truncation)] // back to the f32 pixel domain
        for (v, g) in p.iter_mut().zip(gain) {
            *v = (f64::from(*v) * g) as f32;
        }
    }
    Ok(Row {
        algo,
        psnr_db: cpsnr(&theirs, &ours, ours.len(), 1, 0),
        de: delta_e(&theirs, &ours, raw),
        gain,
        pixels: ours.len(),
    })
}

/// ΔE00 in Lab D65 through the file's `cam_xyz`, rows scaled so camera-neutral is D65 white.
fn delta_e(a: &[Rgb], b: &[Rgb], raw: &RawImage) -> Option<DeStats> {
    let white = D65_XY.to_xyz().ok()?;
    let mut m = raw.color.cam_xyz.map(|row| row.map(f64::from));
    for row in &mut m {
        let response: f64 = row.iter().zip(white).map(|(a, b)| a * b).sum();
        if response.abs() < 1e-9 {
            return None;
        }
        *row = row.map(|v| v / response);
    }
    let inv = mat_inv(&m).ok()?;
    let lab = |p: &[Rgb]| {
        p.iter()
            .map(|px| {
                let cam = std::array::from_fn(|c| f64::from(px[c] * raw.color.wb_as_shot[c]));
                xyz_to_lab(mat_vec(&inv, cam), white)
            })
            .collect::<Vec<_>>()
    };
    Some(image_stats(&lab(a), &lab(b), None))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Standalone HTML report, one entry per input file.
#[must_use]
pub fn html(files: &[(String, Result<Vec<Row>, OracleError>)]) -> String {
    let mut out = String::from(concat!(
        "<!doctype html><meta charset=\"utf-8\"><title>LibRaw oracle</title>",
        "<style>td,th{border:1px solid #999;padding:4px 8px}table{border-collapse:collapse}</style>",
        "<h1>LiteRAW vs LibRaw dcraw_process (report only)</h1><table>",
        "<tr><th>file<th>algorithm<th>PSNR dB<th>ΔE00 mean<th>p95<th>p99<th>gain R/G/B<th>pixels</tr>",
    ));
    // Writing to a String cannot fail.
    for (name, result) in files {
        let name = escape(name);
        match result {
            Ok(rows) => {
                for r in rows {
                    let de = r.de.map_or_else(
                        || "<td>–<td>–<td>–".to_string(),
                        |d| format!("<td>{:.3}<td>{:.3}<td>{:.3}", d.mean, d.p95, d.p99),
                    );
                    let [gr, gg, gb] = r.gain;
                    let _ = write!(
                        out,
                        "<tr><td>{name}<td>{}<td>{:.2}{de}<td>{gr:.4} / {gg:.4} / {gb:.4}<td>{}</tr>",
                        r.algo, r.psnr_db, r.pixels
                    );
                }
            }
            Err(e) => {
                let e = escape(&e.to_string());
                let _ = write!(out, "<tr><td>{name}<td colspan=\"7\">{e}</tr>");
            }
        }
    }
    out.push_str("</table>\n");
    out
}
