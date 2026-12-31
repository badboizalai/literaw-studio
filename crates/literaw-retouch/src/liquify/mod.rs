//! SPEC-R05 parameters, limits, metrics, GPU uniform layout, and CPU displacement field.

mod caps;
mod field;
mod fold;
mod frame;
mod identity;
mod lines;
mod manual;
mod mls;
mod models;
mod params;

pub use caps::{Caps, LEVEL_CAPS, ScaleError, ScaleResult, abs_caps, scale_to_caps};
pub use field::{FieldGrid, GRID_N, displacement, epsilon, falloff, solve};
pub use fold::{Guarded, guard, jacobian_ok, node_jacobians};
pub use frame::{Derived, FaceFrame, LiquifyError, V2, landmarks_px};
pub use identity::{asym_pct, id_drift, procrustes_rms};
pub use lines::{
    LineBend, LineCache, LineCacheKey, LineSet, MIN_LINE_LEN_PX, apply_protect_lines,
    build_person_exclusion, detect_lines, forward_protected, influence_bbox, is_segment_bent,
    measure_line_bend, min_line_length, person_exclusion_from_faces, person_exclusion_from_mask,
    protect_weight, sample_exclusion, segment_bend_px, segments_in_bbox,
};
pub use manual::{
    DabOutcome, EncodedManualGrid, LiquifyBrushTool, LiquifyDab, MANUAL_CODEC, MANUAL_LIMIT_BYTES,
    MANUAL_MAX_GRID_SIDE, MANUAL_QUANT_SCALE, MANUAL_WARN_BYTES, MANUAL_ZSTD_LEVEL, ManualGrid,
    ManualGridError, compose_faces_and_manual, compose_inverse, dab_footprint, sample_field_grid,
};
pub use mls::{MlsMode, mls_forward, mls_rigid_inverse, mls_similarity_inverse};
pub use models::{ControlSet, control_ids, controls};
pub use params::{
    DecodedLiquifyLayer, ImageLiquifyMetrics, Limited, LiquifyFaceParams, LiquifyManualParams,
    LiquifyMetrics, LiquifyParamsError, WarpUniforms, liquify_schema_json, validate_layer,
};
