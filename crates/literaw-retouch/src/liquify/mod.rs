//! SPEC-R05 parameters, limits, metrics, GPU uniform layout, and CPU displacement field.

mod caps;
mod field;
mod fold;
mod frame;
mod identity;
mod lines;
mod manual;
mod metrics;
mod models;
mod params;
mod spline;
mod tps;

pub use caps::{Caps, LEVEL_CAPS, ScaleError, ScaleResult, abs_caps, scale_to_caps};
pub use field::{FieldGrid, GRID_N, falloff, solve};
pub use fold::{Guarded, guard, jacobian_ok};
pub use frame::{Derived, FaceFrame, LiquifyError, V2, landmarks_px};
pub use identity::{asym_pct, id_drift, procrustes_rms};
pub use lines::{
    LineBend, LineCache, LineCacheKey, LineSet, MIN_LINE_LEN_PX, apply_protect_lines,
    build_person_exclusion, detect_lines, influence_bbox, is_segment_bent, measure_line_bend,
    min_line_length, person_exclusion_from_faces, person_exclusion_from_mask, sample_exclusion,
    segment_bend_px, segments_in_bbox,
};
pub use manual::{
    DabOutcome, EncodedManualGrid, LiquifyBrushTool, LiquifyDab, MANUAL_CODEC, MANUAL_LIMIT_BYTES,
    MANUAL_MAX_GRID_SIDE, MANUAL_QUANT_SCALE, MANUAL_WARN_BYTES, MANUAL_ZSTD_LEVEL, ManualGrid,
    ManualGridError, compose_faces_and_manual, compose_inverse, dab_footprint,
};
pub use metrics::{
    EmbedConfig, FaceEmbedder, LiquifyOverlayGeometry, ManualContext, ProtectContext, SolvedFace,
    measure_face, measure_image_lines, overlay_geometry, params_active, solve_and_measure_face,
};
pub use models::{ControlSet, control_ids, controls};
pub use params::{
    DecodedLiquifyLayer, ImageLiquifyMetrics, Limited, LiquifyFaceParams, LiquifyManualParams,
    LiquifyMetrics, LiquifyParamsError, WarpUniforms, liquify_schema_json, validate_layer,
};
pub use spline::{FieldSpline, jacobians};
pub use tps::Tps;
