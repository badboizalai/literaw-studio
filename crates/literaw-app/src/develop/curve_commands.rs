//! `curve_sample` (SPEC-P06 REQ-P06-12, T-P06-10): 4 × 257 curve samples for the curve editor.

use literaw_core::nodes::curve::{CURVE_CONSTS, CurveResolved, CurveSamples};
use literaw_core::params::{Curve, validate_curve};

use crate::ipc::error::IpcError;
use crate::ipc::guard::ipc_guard_with_request;

/// Samples of a validated curve, computed by the same code as the N09 bake.
///
/// # Errors
/// `E_INVALID_ARG{path, …}` for an invalid curve (REQ-P06-12).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the argument by value.
pub async fn curve_sample(curve: Curve) -> Result<CurveSamples, IpcError> {
    ipc_guard_with_request("curve_sample", &curve, || async {
        validate_curve(&curve)?;
        Ok::<_, IpcError>(CurveResolved::from_params(&curve, &CURVE_CONSTS).sample_257())
    })
    .await
}
