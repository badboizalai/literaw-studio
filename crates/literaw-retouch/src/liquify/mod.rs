//! SPEC-R05 parameters, limits, metrics, GPU uniform layout, and CPU displacement field.

mod caps;
mod field;
mod fold;
mod frame;
mod identity;
mod mls;
mod models;
mod params;

pub use caps::{Caps, LEVEL_CAPS, ScaleError, ScaleResult, abs_caps, scale_to_caps};
pub use field::{FieldGrid, GRID_N, displacement, epsilon, falloff, solve};
pub use fold::{Guarded, guard, jacobian_ok, node_jacobians};
pub use frame::{Derived, FaceFrame, LiquifyError, V2, landmarks_px};
pub use identity::{asym_pct, id_drift, procrustes_rms};
pub use mls::{MlsMode, mls_forward, mls_rigid_inverse, mls_similarity_inverse};
pub use models::{ControlSet, control_ids, controls};
pub use params::{
    DecodedLiquifyLayer, ImageLiquifyMetrics, Limited, LiquifyFaceParams, LiquifyManualParams,
    LiquifyMetrics, LiquifyParamsError, WarpUniforms, liquify_schema_json, validate_layer,
};
