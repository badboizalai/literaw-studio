//! SPEC-R05 parameters, limits, metrics, and GPU uniform layout.

mod caps;
mod params;

pub use caps::{Caps, LEVEL_CAPS, abs_caps};
pub use params::{
    DecodedLiquifyLayer, ImageLiquifyMetrics, Limited, LiquifyFaceParams, LiquifyManualParams,
    LiquifyMetrics, LiquifyParamsError, WarpUniforms, liquify_schema_json, validate_layer,
};
