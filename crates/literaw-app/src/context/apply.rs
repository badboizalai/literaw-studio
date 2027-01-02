//! "Áp ngữ cảnh" (REQ-L04-05..09): tone, then the optional preset, then the optional automatic
//! retouch, built on a copy of the params and committed as one History entry.

use std::sync::Arc;

use literaw_ai::face::FaceSet;
use literaw_core::params::{ChangeSource, ParamStore};
use literaw_core::settings::Settings;
use literaw_io::context::{
    ApplyContextOpts, ContextCatalog, LoadedProfile, ToneDefaults, WARMTH_TO_MIRED,
};
use literaw_preset::{PresetLibrary, WbOverlay, WbRelative, resolve_wb};
use serde_json::json;

use super::commands::effective_context;
use super::order;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::IpcResult;
use crate::preset::plan::Preset;
use crate::session::edit_session::{ContextCommit, EditSession};

/// Builds run without the params lock, so an edit made meanwhile restarts them.
const ATTEMPTS: usize = 3;

fn not_ready() -> IpcError {
    IpcError::new(ErrorCode::InvalidState)
}

/// Applies the context of the session. Returns the id of the new History entry, or `None` if
/// nothing changed. `faces` is only called when retouch layers will be made.
///
/// # Errors
/// `E_INVALID_STATE` without a context or when a requested part cannot be built; `E_NO_FACE`
/// when retouch finds no usable face; the read-only code of the session. Nothing changes then.
pub fn apply(
    session: &EditSession,
    catalog: &ContextCatalog,
    library: &PresetLibrary,
    settings: &Settings,
    faces: impl Fn() -> IpcResult<Arc<FaceSet>>,
    opts: &ApplyContextOpts,
) -> IpcResult<Option<u32>> {
    session.writable()?;
    let stored = session.stored_context().ok_or_else(not_ready)?;
    let id = effective_context(catalog, settings, &stored).ok_or_else(not_ready)?;
    let profile = catalog.get(id.as_str()).ok_or_else(not_ready)?;
    let preset = opts
        .with_preset
        .then(|| recommended_preset(library, profile))
        .transpose()?;
    let retouch = opts
        .with_retouch
        .then(|| {
            literaw_retouch::guard::resolve(id.as_str(), profile.retouch_value(), None).context
        })
        .filter(|context| context.retouch_level > 0);

    for _ in 0..ATTEMPTS {
        let base = session.store().clone();
        let mut next = base.clone();
        apply_tone(session, &mut next, profile.tone_defaults)?;
        if let Some(preset) = &preset {
            preset.apply_default(session, &mut next)?;
        }
        if let Some(context) = &retouch {
            next = session.with_auto_retouch(next, &faces()?.faces, context)?;
        }
        match session.commit_context(&base, &stored, next.get(), id.as_str())? {
            ContextCommit::Done(entry) => return Ok(entry),
            ContextCommit::Stale => {}
        }
    }
    Err(not_ready())
}

fn recommended_preset(library: &PresetLibrary, profile: &LoadedProfile) -> IpcResult<Preset> {
    let id = order::recommended(library, profile)
        .into_iter()
        .next()
        .ok_or_else(not_ready)?;
    Preset::new(library.get(&id).map_err(|_| not_ready())?)
}

/// Adds the deltas to the current sliders. WB starts from as-shot, so it does not add up.
fn apply_tone(session: &EditSession, store: &mut ParamStore, tone: ToneDefaults) -> IpcResult<()> {
    let params = store.get();
    let plus = |value: i16, delta: i16| value.saturating_add(delta).clamp(-100, 100);
    let mut patch = json!({
        "tone": {"contrast": plus(params.tone.contrast, tone.contrast_delta)},
        "saturation": plus(params.saturation, tone.saturation_delta),
    });
    if tone.warmth_delta != 0.0 {
        let as_shot = session.as_shot_wb().ok_or_else(not_ready)?;
        let overlay = WbOverlay::Relative {
            relative: WbRelative {
                temp_mired_delta: WARMTH_TO_MIRED * tone.warmth_delta,
                tint_delta: 0,
            },
        };
        for (path, value) in resolve_wb(&overlay, &as_shot) {
            patch["wb"][path.trim_start_matches("/wb/")] = value;
        }
    }
    store.apply_merge_patch(&patch, None, None, ChangeSource::Auto)?;
    Ok(())
}
