//! `dev_wb_info` and `dev_wb_pick` (SPEC-P05 REQ-P05-04/-06/-07, plan §2.5, T-P05-21).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use literaw_color::dng::CameraColorModel;
use literaw_core::nodes::tone::Y_REC2020;
use literaw_core::nodes::wb::{
    self, TEMP_RANGE, TINT_RANGE, WbResolved, WbSource, temp_tint_from_multipliers,
};
use literaw_core::params::{Wb, WbMode};
use literaw_core::pyramid::PreviewPyramid;
use serde::{Deserialize, Serialize};
use serde_json::json;
use specta::Type;
use tauri::State;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::ipc_guard_with_request;
use crate::ipc::version::SessionRegistry;
use crate::session::commands::ParamsJson;

const MAX_RADIUS: u8 = 8;
/// Darker pixels carry no usable chromaticity (plan §2.5).
const DARK_Y: f32 = 1.0 / 1024.0;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TempTint {
    pub temp_k: u16,
    pub tint: i16,
}

/// Response of `dev_wb_info` (contract `tone_types.rs`).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WbInfo {
    pub as_shot: TempTint,
    /// `false`: the file has no usable as-shot WB and `as_shot` is D65.
    pub as_shot_valid: bool,
    /// `None` until Auto WB has been computed for the image.
    pub auto: Option<TempTint>,
}

/// Response of `dev_wb_pick`; `patch` is for `dev_set_params`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WbPickResponse {
    pub patch: ParamsJson,
    /// (temp, tint) was cut to the slider range.
    pub clamped: bool,
    pub valid_fraction: f32,
}

/// The camera-native N04 output of a session and the image's colour data.
pub struct WbFrame {
    /// Shared with the session, L1 is read: RGBA, A = clip bitmask.
    pub pyramid: Arc<PreviewPyramid>,
    /// Full-resolution size, the space of the pick point.
    pub src_size: (u32, u32),
    pub model: CameraColorModel,
    pub as_shot: Option<[f32; 3]>,
    pub auto: Option<WbResolved>,
}

/// Tauri state the render thread publishes into with every settled frame (`session::open`); clones
/// share it.
#[derive(Clone, Default)]
pub struct WbFrames(Arc<Mutex<BTreeMap<String, Arc<WbFrame>>>>);

impl WbFrames {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Arc<WbFrame>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn publish(&self, session_id: &str, frame: WbFrame) {
        self.lock().insert(session_id.to_owned(), Arc::new(frame));
    }

    pub fn remove(&self, session_id: &str) {
        self.lock().remove(session_id);
    }

    fn get(&self, session_id: &str) -> Option<Arc<WbFrame>> {
        self.lock().get(session_id).cloned()
    }
}

fn frame_of(
    sessions: &SessionRegistry,
    frames: &WbFrames,
    session_id: &str,
) -> Result<Arc<WbFrame>, IpcError> {
    sessions.get(session_id)?;
    frames
        .get(session_id)
        .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))
}

/// As-shot and auto white balance of the image as slider values.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_STATE` before its first frame.
#[tauri::command]
pub async fn dev_wb_info(
    sessions: State<'_, SessionRegistry>,
    frames: State<'_, WbFrames>,
    session_id: String,
) -> Result<WbInfo, IpcError> {
    ipc_guard_with_request("dev_wb_info", &session_id, || async {
        let frame = frame_of(&sessions, &frames, &session_id)?;
        let as_shot = wb::resolve(&Wb::default(), frame.as_shot, &frame.model, None);
        Ok::<_, IpcError>(WbInfo {
            as_shot: slider(as_shot.temp_k, as_shot.tint, 1),
            as_shot_valid: as_shot.source != WbSource::AsShotFallbackD65,
            auto: frame.auto.map(|a| slider(a.temp_k, a.tint, 1)),
        })
    })
    .await
}

/// Eyedropper at source pixel `(x, y)`: the white balance that makes the (2r+1)² window grey.
/// Changes no parameter.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_STATE` before its first frame;
/// `E_INVALID_ARG{path:"wb_pick", reason:"out_of_bounds"|"radius"|"clipped_or_dark"}`.
#[tauri::command]
pub async fn dev_wb_pick(
    sessions: State<'_, SessionRegistry>,
    frames: State<'_, WbFrames>,
    session_id: String,
    x: f64,
    y: f64,
    radius: u8,
) -> Result<WbPickResponse, IpcError> {
    ipc_guard_with_request("dev_wb_pick", &(&session_id, x, y, radius), || async {
        let frame = frame_of(&sessions, &frames, &session_id)?;
        pick(&frame, x, y, radius)
    })
    .await
}

fn invalid(reason: &'static str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg)
        .with_param("path", "wb_pick")
        .with_param("reason", reason)
}

/// Slider values: range-clamped, temperature rounded to `step` K, tint to 1.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to the ranges
fn slider(temp_k: f64, tint: f64, step: u16) -> TempTint {
    let step = f64::from(step);
    let temp_k = temp_k.clamp(f64::from(TEMP_RANGE.0), f64::from(TEMP_RANGE.1));
    TempTint {
        temp_k: ((temp_k / step).round() * step) as u16,
        tint: tint
            .clamp(f64::from(TINT_RANGE.0), f64::from(TINT_RANGE.1))
            .round() as i16,
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // pixel indices are clamped to the image; at most 17² pixels
fn pick(frame: &WbFrame, x: f64, y: f64, radius: u8) -> Result<WbPickResponse, IpcError> {
    if !(1..=MAX_RADIUS).contains(&radius) {
        return Err(invalid("radius"));
    }
    let (src_w, src_h) = frame.src_size;
    if !((0.0..f64::from(src_w)).contains(&x) && (0.0..f64::from(src_h)).contains(&y)) {
        return Err(invalid("out_of_bounds"));
    }
    // Window around the cached pixel that holds the point, cut at the image edges.
    let span = |s: f64, src: u32, len: u32| {
        let at = ((s * f64::from(len) / f64::from(src)) as u32).min(len.saturating_sub(1));
        let r = u32::from(radius);
        at.saturating_sub(r)..(at + r + 1).min(len)
    };
    let level = frame
        .pyramid
        .level(1)
        .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
    let cols = span(x, src_w, level.w);
    let rows = span(y, src_h, level.h);
    let total = cols.len() * rows.len();

    let mut sum = [0.0f64; 3];
    let mut valid = 0usize;
    for row in rows {
        for col in cols.clone() {
            let px = level
                .data
                .get(row as usize * level.w as usize + col as usize)
                .ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
            let luma: f32 = (0..3).map(|c| Y_REC2020[c] * px[c]).sum();
            // NaN luma fails the comparison and is skipped.
            if px[3] == 0.0 && luma > DARK_Y {
                for c in 0..3 {
                    sum[c] += f64::from(px[c]);
                }
                valid += 1;
            }
        }
    }
    if valid == 0 || valid * 2 < total || !sum.iter().all(|s| s.is_finite() && *s > 0.0) {
        return Err(invalid("clipped_or_dark"));
    }
    let mul = [sum[1] / sum[0], 1.0, sum[1] / sum[2]].map(|m| m as f32);
    let (temp_k, tint, converged) = temp_tint_from_multipliers(&frame.model, mul);
    let clamped = !converged
        || !(f64::from(TEMP_RANGE.0)..=f64::from(TEMP_RANGE.1)).contains(&temp_k)
        || !(f64::from(TINT_RANGE.0)..=f64::from(TINT_RANGE.1)).contains(&tint);
    let picked = slider(temp_k, tint, 50);
    Ok(WbPickResponse {
        patch: ParamsJson(json!({"wb": {
            "mode": WbMode::Picker,
            "temp_k": picked.temp_k,
            "tint": picked.tint,
        }})),
        clamped,
        valid_fraction: valid as f32 / total as f32,
    })
}
