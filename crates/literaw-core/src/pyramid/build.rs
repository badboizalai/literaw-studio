//! SPEC-P11 T-P11-04 — mosaic → pyramid cho khung đầu khi mở ảnh (REQ-P11-03, plan §2.2).

use tracing::debug_span;

use super::{LinearImage, PreviewPyramid, PyramidError};
use crate::geom::VignetteParamsGpu;
use crate::nodes::demosaic::halfsize::{HalfSizeError, halfsize_cpu};
use crate::nodes::demosaic::normalize::{NormMosaic, NormalizeError, RawMosaic, normalize_cpu};
use crate::nodes::demosaic::tile::Roi;
use crate::nodes::lens_vignette::apply_vignette_cfa;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum BuildError {
    #[error(transparent)]
    Normalize(#[from] NormalizeError),
    #[error(transparent)]
    HalfSize(#[from] HalfSizeError),
    #[error(transparent)]
    Pyramid(#[from] PyramidError),
}

/// N01 → half-size superpixel của P03 (L1) → box 2× (L2..L4), camera-native linear đã gỡ
/// `wb_ref` như đầu ra N04 (REQ-P03-02).
///
/// L1 là ảnh half-size nên `dims(0)` bằng 2× của nó: hụt pixel lẻ cuối với Bayer, và 2/3 cảm biến
/// với X-Trans (khối 3×3).
///
/// shortcut: chạy CPU (`halfsize_cpu`), alpha = 0 (chưa có bitmask clip của N04); chuyển sang
/// `halfsize.wgsl` khi app có `wgpu::Device`.
///
/// # Errors
/// Mosaic không hợp lệ (cỡ buffer, số mức black) hoặc CFA không phải Bayer/X-Trans.
pub fn build_from_mosaic(raw: &RawMosaic<'_>) -> Result<PreviewPyramid, BuildError> {
    build_from_mosaic_with_vignette(raw, None)
}

/// Builds the preview seed with N02 between normalization and half-size demosaic.
///
/// # Errors
/// See [`build_from_mosaic`].
pub fn build_from_mosaic_with_vignette(
    raw: &RawMosaic<'_>,
    vignette: Option<&VignetteParamsGpu>,
) -> Result<PreviewPyramid, BuildError> {
    let full = Roi {
        x: 0,
        y: 0,
        w: raw.width,
        h: raw.height,
    };
    let mut norm = debug_span!("pyramid.normalize").in_scope(|| normalize_cpu(raw, full))?;
    if let Some(v) = vignette {
        debug_span!("pyramid.vignette")
            .in_scope(|| apply_vignette_cfa(&mut norm, raw.width as usize, raw.height as usize, v));
    }
    let half = debug_span!("pyramid.halfsize").in_scope(|| {
        halfsize_cpu(&NormMosaic {
            data: &norm,
            width: raw.width,
            height: raw.height,
            cfa: raw.cfa,
            wb_ref: raw.wb_ref,
        })
    })?;
    drop(norm);
    let [r, g, b] = raw.wb_ref;
    let l1 = LinearImage {
        w: half.width,
        h: half.height,
        data: half
            .rgb
            .iter()
            .map(|p| [p[0] / r, p[1] / g, p[2] / b, 0.0])
            .collect(),
    };
    drop(half);
    let mut pyramid = PreviewPyramid::new(l1.w * 2, l1.h * 2);
    debug_span!("pyramid.levels").in_scope(|| pyramid.build_from(1, &l1))?;
    Ok(pyramid)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::nodes::demosaic::pad::Cfa;

    const XTRANS: Cfa = Cfa::XTrans([
        [1, 2, 1, 1, 0, 1],
        [0, 1, 0, 2, 1, 2],
        [1, 2, 1, 1, 0, 1],
        [1, 0, 1, 1, 2, 1],
        [2, 1, 2, 0, 1, 0],
        [1, 0, 1, 1, 2, 1],
    ]);

    /// Mosaic phẳng: kênh c có tín hiệu `level[c]` (0..1) trên black 1000, white 11000.
    fn build(cfa: &Cfa, w: u32, h: u32, level: [u16; 3]) -> PreviewPyramid {
        let mosaic: Vec<u16> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (y, x)))
            .map(|(y, x)| 1000 + level[usize::from(cfa.color_at(y, x))])
            .collect();
        build_from_mosaic(&RawMosaic {
            mosaic: &mosaic,
            width: w,
            height: h,
            cfa,
            black_per_cfa: &vec![1000.0; cfa.period() * cfa.period()],
            white: 11000.0,
            wb_ref: [2.0, 1.0, 1.5],
        })
        .expect("build")
    }

    // TC-INT-PYR-001 (core): L1..L4 từ mosaic, camera-native (wb_ref đã gỡ), kích thước lẻ và X-Trans.
    #[test]
    fn mosaic_gives_l1_to_l4_without_the_reference_wb() {
        // Khối superpixel 2 (Bayer) / 3 (X-Trans, có thể mất một khối vì pha).
        for (cfa, w, h, step) in [
            (Cfa::Bayer([[0, 1], [1, 2]]), 65, 49, 2),
            (XTRANS, 72, 48, 3),
        ] {
            let p = build(&cfa, w, h, [5000, 2500, 7500]);
            let l1 = p.dims(1);
            assert!(w / step - l1.0 <= 1 && h / step - l1.1 <= 1, "{l1:?}");
            for k in 1..=4 {
                let level = p.level(k).expect("level");
                assert_eq!((level.w, level.h), p.dims(k));
                for px in &level.data {
                    for (got, want) in px.iter().zip([0.5, 0.25, 0.75, 0.0]) {
                        assert!((got - want).abs() < 1e-5, "L{k}: {px:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn bad_mosaic_is_an_error() {
        let raw = RawMosaic {
            mosaic: &[0; 16],
            width: 4,
            height: 4,
            cfa: &Cfa::None,
            black_per_cfa: &[0.0],
            white: 1.0,
            wb_ref: [1.0; 3],
        };
        assert!(matches!(
            build_from_mosaic(&raw),
            Err(BuildError::Normalize(NormalizeError::UnsupportedCfa))
        ));
    }
}
