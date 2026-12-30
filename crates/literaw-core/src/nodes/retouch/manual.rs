//! M01 brush adapter for the R01 manual dodge/burn layer.

use literaw_color::oklab::OklabWork;
use literaw_retouch::skin::{
    manual::{accumulate_stroke, manual_delta},
    smooth::apply_delta,
};

use crate::mask::{
    coord::{CoordMap, RenderRegion},
    stroke::{CpuStrokes, StrokeRasterizer},
};
use crate::params::mask::{MaskError, PressureMap, Stroke};

pub use literaw_retouch::skin::{DnbManualParams, DnbSign, DnbStroke};

/// Apply manual dodge and burn to linear Rec.2020 pixels in one render region.
/// Supply the sampled B1 lightness and, for skin-only painting, the resolved
/// skin alpha in the same region. Missing skin alpha makes a skin-only layer
/// an identity operation.
///
/// # Errors
/// Returns a mask error when layer parameters or encoded stroke points are
/// invalid, or a stroke exceeds M01 raster limits. Pixels remain untouched.
/// # Panics
/// Panics if the supplied pixel or plane lengths disagree with the region.
pub fn apply_manual(
    oklab: &OklabWork,
    pixels: &mut [[f32; 3]],
    b1: &[f32],
    skin_alpha: Option<&[f32]>,
    params: &DnbManualParams,
    region: RenderRegion,
    map: &dyn CoordMap,
) -> Result<(), MaskError> {
    if params.strokes.is_empty() || (params.skin_only && skin_alpha.is_none()) {
        return Ok(());
    }

    assert_eq!(pixels.len(), region.w as usize * region.h as usize);
    assert_eq!(b1.len(), pixels.len());
    params.validate().map_err(|error| MaskError::InvalidArg {
        path: "/params".into(),
        reason: error.to_string(),
        max: None,
    })?;

    let rasterizer = CpuStrokes::default();
    let mut sum = vec![0.0; pixels.len()];
    for stroke in &params.strokes {
        let brush = Stroke {
            r: stroke.radius,
            feather: f32::from(stroke.feather) / 100.0,
            flow: stroke.flow_pct / 100.0,
            density: 1.0,
            erase: false,
            auto_mask: false,
            pressure: PressureMap::None,
            pts: stroke.pts.clone(),
        };
        let footprint = rasterizer.rasterize(&[brush], region, map, None)?;
        accumulate_stroke(&mut sum, &footprint, stroke);
    }

    let opaque;
    let alpha = if let Some(alpha) = skin_alpha.filter(|_| params.skin_only) {
        alpha
    } else {
        opaque = vec![1.0; pixels.len()];
        &opaque
    };
    apply_delta(oklab, pixels, alpha, |i| manual_delta(sum[i], b1[i]));
    Ok(())
}
