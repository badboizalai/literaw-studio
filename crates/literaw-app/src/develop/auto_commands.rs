//! Auto tone proposal IPC (SPEC-P05 REQ-P05-19, plan §8).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use literaw_core::stats::auto_tone::auto_tone;
use tauri::State;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::ipc_guard_with_request;
use crate::ipc::version::SessionRegistry;
use crate::session::commands::ParamsJson;

/// L3 N07 output with base exposure applied and user EV set to zero.
pub struct AutoToneFrame {
    /// Scene-linear working RGB, with the clip mask in A, in row-major order.
    pub rgba: Arc<[[f32; 4]]>,
    pub width: usize,
    /// Optional face boxes `[x, y, width, height]` in L3 pixels.
    pub faces: Vec<[f32; 4]>,
}

/// State for the renderer to publish the analysis frame for each open session.
/// T-P11-15 supplies the renderer publisher and removes frames on invalidation or close.
#[derive(Default)]
pub struct AutoToneFrames(Mutex<BTreeMap<String, Arc<AutoToneFrame>>>);

impl AutoToneFrames {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Arc<AutoToneFrame>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn publish(&self, session_id: &str, frame: AutoToneFrame) {
        self.lock().insert(session_id.to_owned(), Arc::new(frame));
    }

    pub fn remove(&self, session_id: &str) {
        self.lock().remove(session_id);
    }

    fn get(&self, session_id: &str) -> Option<Arc<AutoToneFrame>> {
        self.lock().get(session_id).cloned()
    }
}

/// Proposes one merge patch for `dev_set_params`. White balance is opt-in.
/// # Errors
/// `E_NOT_FOUND` if the session is closed, `E_INVALID_STATE` until an analysis frame exists,
/// or `E_UNKNOWN` if the computation worker fails.
#[tauri::command]
pub async fn dev_auto_tone(
    sessions: State<'_, SessionRegistry>,
    frames: State<'_, AutoToneFrames>,
    session_id: String,
    include_wb: Option<bool>,
) -> Result<ParamsJson, IpcError> {
    let include_wb = include_wb.unwrap_or_default();
    ipc_guard_with_request("dev_auto_tone", &(&session_id, include_wb), || async {
        sessions.get(&session_id)?;
        let frame = frames
            .get(&session_id)
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
        tauri::async_runtime::spawn_blocking(move || {
            ParamsJson(auto_tone(
                &frame.rgba,
                frame.width,
                &frame.faces,
                include_wb,
            ))
        })
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))
    })
    .await
}
