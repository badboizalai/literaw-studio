//! Typed IPC events, 16 KB payload check, and per-session monotonic version tracking
//! (SPEC-F04: REQ-F04-07, REQ-F04-08, REQ-F04-09; CHG-010).

use super::ai::{AiLicenses, AiModelStateDto};
use super::error::IpcError;
use super::retouch_guardrails::{GuardLimitReport, GuardMeterBars, GuardWarning};
use literaw_color::lut::CubeFile;
use literaw_core::nodes::look::LookResolved;
use literaw_core::nodes::look::encode::InputSpace;
use literaw_core::nodes::look::resolve::{FILM_SIM_PTR, LUT_ID_PTR};
pub use literaw_core::params::ChangeSource;
use literaw_core::params::Look;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, Runtime};
use tauri_specta::Event;

/// Maximum serialized JSON payload size for any IPC event (16 KB, REQ-F04-08).
pub const MAX_EVENT_PAYLOAD: usize = 16 * 1024;

/// Names of all frame events registered in [`super::events`].
pub const REGISTERED_EVENT_NAMES: &[&str] = &[
    DevParamsChanged::NAME,
    DevDegraded::NAME,
    DevRenderState::NAME,
    DevOpenFailed::NAME,
    DevMaskState::NAME,
    DevHealState::NAME,
    DevGuardChanged::NAME,
    DevGuardMeter::NAME,
    DevGuardLimit::NAME,
    DevGuardBatch::NAME,
    crate::session::events::DevSidecarState::NAME,
    SettingsChanged::NAME,
    AppLocaleChanged::NAME,
    AppOpenPaths::NAME,
    AiModelRequired::NAME,
    AiModelReady::NAME,
    AiModelState::NAME,
    AiRuntimeChanged::NAME,
];

/// Monotonic parameter version returned by session mutations (REQ-F04-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ParamsVersion {
    pub params_version: u32,
}

/// Emitted when develop parameters change for an open session (REQ-F04-07).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "dev://params-changed")]
#[serde(rename_all = "camelCase")]
pub struct DevParamsChanged {
    pub session_id: String,
    pub version: u32,
    pub source: ChangeSource,
}

/// Reason a develop session entered degraded rendering mode (`dev://degraded`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DegradeReason {
    GpuLost,
    CpuFallback,
    LowMemory,
    GpuSwitch,
    // A referenced LUT file is missing (CHG-0017, SPEC-P08 Q-P08-04).
    LutMissing,
    // AI denoise is unavailable; the classic path is used (CHG-0018, SPEC-P09 Q-P09-06).
    AiUnavailable,
}

/// Emitted when a develop session degrades (e.g. GPU lost or CPU fallback).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "dev://degraded")]
#[serde(rename_all = "camelCase")]
pub struct DevDegraded {
    pub session_id: String,
    pub reason: DegradeReason,
    /// Optional JSON Pointer into develop params (never an OS path, Hiến chương 1.4),
    /// e.g. `"/look/lut_id"` or `"/look/film_sim"` for `lut_missing` (CHG-0048).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl DevDegraded {
    /// Builds a `dev://degraded` event for a missing LUT (CHG-0048, Q-P08-04).
    /// Only accepts the JSON Pointers `"/look/lut_id"` or `"/look/film_sim"`, never an OS path
    /// (Hiến chương 1.4).
    #[must_use]
    pub fn lut_missing(session_id: impl Into<String>, pointer: &str) -> Option<Self> {
        if !matches!(pointer, FILM_SIM_PTR | LUT_ID_PTR) {
            return None;
        }
        Some(Self {
            session_id: session_id.into(),
            reason: DegradeReason::LutMissing,
            path: Some(pointer.to_owned()),
        })
    }
}

/// Deduplicates `dev://degraded{reason:"lut_missing", path}` to once per `(sessionId, lutId)`
/// (SPEC-P08 T-P08-10, Q-P08-04, AC-P08-08).
#[derive(Debug, Default)]
pub struct LutMissingGate {
    seen: Mutex<HashSet<(String, String)>>,
}

impl LutMissingGate {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolves `look` via `resolve_look` and calls `emit` at most once per `(session_id, id)`
    /// for each missing `film_sim` / `lut_id`, carrying only its JSON Pointer (`"/look/film_sim"`
    /// or `"/look/lut_id"`), never an OS path.
    pub fn resolve_and_emit(
        &self,
        session_id: &str,
        look: &Look,
        load: impl Fn(&str) -> Option<(Arc<CubeFile>, InputSpace)>,
        mut emit: impl FnMut(DevDegraded),
    ) -> LookResolved {
        let film_sim = look.film_sim.as_deref();
        let lut_id = look.lut_id.as_deref();
        let (resolved, missing) = LookResolved::from_look(look, load);
        if !missing.is_empty() {
            let mut seen = self
                .seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for ptr in missing {
                let id = match ptr {
                    FILM_SIM_PTR => film_sim,
                    LUT_ID_PTR => lut_id,
                    _ => None,
                };
                if let Some(id) = id
                    && seen.insert((session_id.to_owned(), id.to_owned()))
                    && let Some(ev) = DevDegraded::lut_missing(session_id, ptr)
                {
                    emit(ev);
                }
            }
        }
        resolved
    }

    /// Clears deduplication state when a session closes.
    pub fn remove_session(&self, session_id: &str) {
        let mut seen = self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        seen.retain(|(sid, _)| sid != session_id);
    }
}

/// Emitted when user settings change; carries only JSON Pointer paths (CHG-009).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "settings://changed")]
#[serde(rename_all = "camelCase")]
pub struct SettingsChanged {
    pub paths: Vec<String>,
}

/// Emitted when the active UI locale changes (SPEC-F05).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "app://locale-changed")]
#[serde(rename_all = "camelCase")]
pub struct AppLocaleChanged {
    pub locale: String,
}

/// Files or folders to open, from the command line or a second instance (REQ-U01-15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "app://open-paths")]
#[serde(rename_all = "camelCase")]
pub struct AppOpenPaths {
    pub paths: Vec<String>,
}

/// A model must be downloaded; the UI asks for consent first (REQ-M02-06).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "ai://model-required")]
#[serde(rename_all = "camelCase")]
pub struct AiModelRequired {
    pub model_id: String,
    pub size_bytes: u32,
    pub license: AiLicenses,
    pub attribution: Option<String>,
    /// Air-gapped: offer the offline import instead.
    pub offline: bool,
}

/// A model was downloaded or imported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "ai://model-ready")]
#[serde(rename_all = "camelCase")]
pub struct AiModelReady {
    pub model_id: String,
    pub version: String,
}

/// The state of a model changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "ai://model-state")]
#[serde(rename_all = "camelCase")]
pub struct AiModelState {
    pub model_id: String,
    pub state: AiModelStateDto,
}

/// Why the AI provider changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AiChangeReason {
    Init,
    User,
    CpuFallback,
    Fp32Fallback,
    DeviceLost,
}

/// The provider AI runs on changed (REQ-M02-13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "ai://runtime-changed")]
#[serde(rename_all = "camelCase")]
pub struct AiRuntimeChanged {
    /// `directml` or `cpu`.
    pub provider: String,
    pub adapter_name: Option<String>,
    pub reason: AiChangeReason,
    pub model_id: Option<String>,
}

/// What the render loop of a develop session is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum RenderPhase {
    /// The RAW is not decoded yet (CHG-0038).
    Loading,
    Idle,
    /// Rendering an interactive frame.
    Rendering,
    /// Rendering the settled frame.
    Refining,
}

/// Quality of the frame a `dev://render-state` event is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum RenderQuality {
    Interactive,
    Settled,
}

/// Emitted as a develop session renders (`dev://render-state`, REQ-P02-16).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "dev://render-state")]
#[serde(rename_all = "camelCase")]
pub struct DevRenderState {
    pub session_id: String,
    pub state: RenderPhase,
    pub quality: RenderQuality,
    #[serde(rename = "gen")]
    pub generation: u32,
    /// `paramsVersion` the frame reflects.
    pub version: u32,
    /// Render time; `0` until the frame is done.
    pub ms: u32,
    /// `true` when N17 clamped out-of-source samples on the latest settled render (CHG-0059/0060).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub out_of_bounds: bool,
}

/// The background decode of an open failed (`dev://open-failed`, CHG-0038). The session stays open.
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
#[tauri_specta(event_name = "dev://open-failed")]
#[serde(rename_all = "camelCase")]
pub struct DevOpenFailed {
    pub session_id: String,
    pub error: IpcError,
}

/// Whether the AI part of a mask can be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MaskAiState {
    Ok,
    AiPending,
    AiUnavailable,
}

/// Progress of the patch of one heal op.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum HealTaskState {
    Preview,
    Computing,
    Settled,
    Failed,
    Cancelled,
}

/// Emitted when the task of a heal op changes state (SPEC-M06 `contracts/ipc-heal.md` §2).
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
#[tauri_specta(event_name = "dev://heal-state")]
#[serde(rename_all = "camelCase")]
pub struct DevHealState {
    pub session_id: String,
    pub op_id: String,
    pub params_version: u32,
    /// Orders updates of the session; a smaller one is stale.
    #[serde(rename = "gen")]
    pub generation: u32,
    pub state: HealTaskState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<IpcError>,
}

/// A mask or the stroke budget of the image changed (`dev://mask-state`, CHG-0083).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "dev://mask-state")]
#[serde(rename_all = "camelCase")]
pub struct DevMaskState {
    pub session_id: String,
    pub version: u32,
    pub mask_id: String,
    pub state: MaskAiState,
    /// Encoded stroke bytes of the whole image.
    pub stroke_bytes: u32,
    /// Over 1.5 MiB (REQ-M01-18).
    pub budget_warn: bool,
}

/// The warnings of an image changed (`dev://guard-changed`, SPEC-R06).
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
#[tauri_specta(event_name = "dev://guard-changed")]
#[serde(rename_all = "camelCase")]
pub struct DevGuardChanged {
    pub session_id: String,
    pub params_version: u32,
    pub warnings: Vec<GuardWarning>,
}

/// Panel bars of one face after a measurement (`dev://guard-meter`).
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
#[tauri_specta(event_name = "dev://guard-meter")]
#[serde(rename_all = "camelCase")]
pub struct DevGuardMeter {
    pub session_id: String,
    pub params_version: u32,
    pub face_id: String,
    pub bars: GuardMeterBars,
    pub plastic: Option<f32>,
}

/// An automatic source held parameters back (`dev://guard-limit`).
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
#[tauri_specta(event_name = "dev://guard-limit")]
#[serde(rename_all = "camelCase")]
pub struct DevGuardLimit {
    pub session_id: String,
    pub params_version: u32,
    pub report_id: String,
    pub report: GuardLimitReport,
}

/// G-10, once at the end of a batch (`dev://guard-batch`).
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
#[tauri_specta(event_name = "dev://guard-batch")]
#[serde(rename_all = "camelCase")]
pub struct DevGuardBatch {
    pub batch_id: String,
    pub warning: GuardWarning,
}

/// Tracks monotonically increasing `paramsVersion` counters per open edit session (REQ-F04-07).
#[derive(Debug, Default)]
pub struct SessionVersions {
    versions: Mutex<HashMap<String, u32>>,
}

impl SessionVersions {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current version for `session_id` (`0` before the first mutation).
    #[must_use]
    pub fn current(&self, session_id: &str) -> u32 {
        let map = self
            .versions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.get(session_id).copied().unwrap_or(0)
    }

    /// Advances `session_id`'s version monotonically and returns the new [`ParamsVersion`].
    #[must_use]
    pub fn next(&self, session_id: &str) -> ParamsVersion {
        let mut map = self
            .versions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = map.entry(session_id.to_owned()).or_insert(0);
        *entry = entry.saturating_add(1);
        ParamsVersion {
            params_version: *entry,
        }
    }

    /// Advances `session_id`'s version and builds a [`DevParamsChanged`] event carrying it.
    #[must_use]
    pub fn next_params_changed(
        &self,
        session_id: impl Into<String>,
        source: ChangeSource,
    ) -> DevParamsChanged {
        let session_id = session_id.into();
        let version = self.next(&session_id).params_version;
        DevParamsChanged {
            session_id,
            version,
            source,
        }
    }

    /// Removes version state when a session closes.
    pub fn remove(&self, session_id: &str) {
        let mut map = self
            .versions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.remove(session_id);
    }
}

struct ByteCounter(usize);

impl io::Write for ByteCounter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(buf.len());
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Computes the serialized JSON byte length of `event` without allocating a buffer.
///
/// # Errors
/// Propagates `serde_json::Error` if serialization fails.
pub fn serialized_event_size<T: Serialize>(event: &T) -> Result<usize, serde_json::Error> {
    let mut counter = ByteCounter(0);
    serde_json::to_writer(&mut counter, event)?;
    Ok(counter.0)
}

/// Checks that `event`'s serialized JSON payload is ≤ [`MAX_EVENT_PAYLOAD`] (REQ-F04-08/09).
///
/// In debug builds, exceeding the limit trips `debug_assert!`. In release builds, logs a
/// warning with the event name and returns the size without truncating the payload.
///
/// # Errors
/// Propagates `serde_json::Error` if serialization fails.
pub fn check_event_size<E>(event: &E) -> Result<usize, serde_json::Error>
where
    E: Event + Serialize,
{
    let size = serialized_event_size(event)?;
    if size > MAX_EVENT_PAYLOAD {
        debug_assert!(
            size <= MAX_EVENT_PAYLOAD,
            "IPC event `{}` payload is {} bytes, exceeding {} byte limit",
            E::NAME,
            size,
            MAX_EVENT_PAYLOAD
        );
        #[cfg(not(debug_assertions))]
        eprintln!(
            "WARN: IPC event `{}` payload is {} bytes, exceeding {} byte limit",
            E::NAME,
            size,
            MAX_EVENT_PAYLOAD
        );
    }
    Ok(size)
}

/// Emits a typed event after verifying its serialized JSON payload is ≤ [`MAX_EVENT_PAYLOAD`].
///
/// # Errors
/// Returns [`tauri::Error`] if serialization or Tauri emission fails.
pub fn emit_checked<E, R, H>(handle: &H, event: &E) -> tauri::Result<()>
where
    E: Event + Serialize,
    R: Runtime,
    H: Emitter<R> + Manager<R>,
{
    check_event_size(event)?;
    event.emit(handle)
}
