//! Opening an image: sidecar → [`EditSession`] → autosave (SPEC-P13 REQ-P13-06, -11; T-P13-08).

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use literaw_core::graph::Roi;
use literaw_core::params::{ChangeSource, DevelopParams, ParamChange, ParamStore, SourceKind};
use literaw_io::sidecar::{
    HISTORY_PERSIST_DEFAULT, History, LoadWarning, MAX_SIDECAR_BYTES, Meta, ParamChangeLite,
    SIDECAR_SCHEMA_VERSION, SidecarDoc, SidecarError, SidecarWriter, SourceInfo, WritePolicy,
    load_recovering, sidecar_path,
};
use serde_json::{Map, Value, json};

use super::close::FLUSH_TIMEOUT;
use super::edit_session::EditSession;
use super::events::{DevSidecarState, SidecarReason, SidecarSaveState, watch_sidecar};
use super::history_commands::DevHistoryChanged;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::DevParamsChanged;
use crate::ipc::version::SessionRegistry;

/// Highest DRT/tone constant set this build renders (REQ-P13-43).
const PROCESS_VERSION: u32 = 1;

/// What the caller knows about the image being opened.
pub struct OpenRequest<'a> {
    pub session_id: String,
    pub image_id: String,
    pub image: &'a Path,
    pub source: SourceInfo,
    /// Settled view: region and pyramid level.
    pub view: (Roi, u8),
    /// `yyyymmddTHHMMSS`, names a corrupt sidecar that is moved aside.
    pub stamp: &'a str,
}

/// How the sidecar was found.
#[derive(Debug, Default)]
pub struct Opened {
    pub readonly: bool,
    pub warnings: Vec<LoadWarning>,
    pub from_bak: bool,
    /// Where a broken sidecar was moved to (REQ-P13-07).
    pub corrupt: Option<PathBuf>,
}

/// Loads the sidecar of `request.image` and registers its session; every later change is handed to
/// `writer`. A sidecar from a newer app opens read-only.
///
/// # Errors
/// `E_SIDECAR_WRITE` if edits still pending from an earlier session cannot be written first;
/// `E_SIDECAR_CORRUPT` if the sidecar cannot be read.
pub fn open_session(
    sessions: &SessionRegistry,
    writer: &Arc<SidecarWriter>,
    request: OpenRequest<'_>,
    on_params: impl Fn(DevParamsChanged) + Send + Sync + 'static,
    on_state: impl Fn(DevSidecarState) + Send + Sync + 'static,
    on_history: impl Fn(DevHistoryChanged) + Send + Sync + 'static,
) -> Result<Opened, IpcError> {
    let OpenRequest {
        session_id,
        image_id,
        image,
        source,
        view,
        stamp,
    } = request;
    // Loading the file under unwritten bytes would let the next autosave drop them.
    writer
        .flush(image, FLUSH_TIMEOUT)
        .map_err(|_| IpcError::new(ErrorCode::SidecarWrite))?;

    let path = sidecar_path(image);
    let kind = source.kind;
    let mut opened = Opened::default();
    let loaded = match load_recovering(&path, &source.fast_hash, source.size, stamp) {
        Ok(recovered) => {
            opened.from_bak = recovered.from_bak;
            opened.corrupt = recovered.corrupt;
            Some(recovered.loaded)
        }
        Err(SidecarError::Newer(_)) => None,
        Err(e) => {
            tracing::warn!(error = %e, "sidecar not loaded");
            return Err(IpcError::new(ErrorCode::SidecarCorrupt).with_param("reason", "read"));
        }
    };
    let (params, doc) = match loaded {
        Some(Some(loaded)) => {
            opened.warnings = loaded.warnings;
            let doc = loaded.doc;
            opened.readonly = doc.process_version > PROCESS_VERSION;
            (doc.params.clone(), Some(doc))
        }
        Some(None) => {
            let doc = fresh_doc(source);
            (doc.params.clone(), Some(doc))
        }
        None => {
            opened.readonly = true;
            (readable_params(&path, kind), None)
        }
    };

    let (history, changes) = channel();
    let store = ParamStore::new(params, kind);
    let readonly = opened.readonly.then_some(ErrorCode::SidecarNewer);
    let session = if let Some(doc) = doc.filter(|_| !opened.readonly) {
        watch_sidecar(writer, image, session_id.clone(), on_state);
        let id = session_id.clone();
        let autosave = Arc::new(Mutex::new(Autosave {
            changes,
            doc,
            writer: writer.clone(),
            image: image.to_path_buf(),
            on_history: Box::new(move |doc| {
                on_history(DevHistoryChanged::new(id.clone(), &doc.history));
            }),
        }));
        let saver = autosave.clone();
        EditSession::new(session_id, image_id, store, view, history, move |event| {
            // The session sends the change to `history` before it emits, under its lock.
            saver.lock().unwrap_or_else(PoisonError::into_inner).save();
            on_params(event);
        })
        .bind_autosave(autosave)
    } else {
        on_state(DevSidecarState {
            session_id: session_id.clone(),
            state: SidecarSaveState::Readonly,
            reason: Some(SidecarReason::Newer),
            saved_at: None,
        });
        EditSession::new(session_id, image_id, store, view, history, on_params)
    };
    sessions.open(session.bind_sidecar(image.to_path_buf(), readonly));
    Ok(opened)
}

/// The document of an open session and the changes not yet in it.
pub(super) struct Autosave {
    changes: Receiver<ParamChange>,
    pub(super) doc: SidecarDoc,
    writer: Arc<SidecarWriter>,
    image: PathBuf,
    on_history: Box<dyn Fn(&SidecarDoc) + Send>,
}

impl Autosave {
    // shortcut: serializes the whole document on every patch, under the session lock; move to a
    // thread if a heavy sidecar (1000 heal ops) makes sliders lag.
    pub(super) fn save(&mut self) {
        while let Ok(change) = self.changes.try_recv() {
            self.apply(&change);
        }
        let history = std::mem::take(&mut self.doc.history);
        self.doc.history = history.persisted_history(HISTORY_PERSIST_DEFAULT);
        let bytes = self
            .doc
            .to_value()
            .and_then(|v| Ok(serde_json::to_vec_pretty(&v)?));
        self.doc.history = history;
        match bytes {
            Ok(mut bytes) => {
                bytes.push(b'\n');
                self.writer
                    .submit(&self.image, Arc::new(bytes), WritePolicy::Autosave);
            }
            Err(e) => tracing::error!(error = %e, "sidecar not serialized"),
        }
        (self.on_history)(&self.doc);
    }

    fn apply(&mut self, change: &ParamChange) {
        // The merge patch that sets each changed path; `null` = back to default.
        let mut patch = json!({});
        for path in &change.changed_paths {
            let mut slot = &mut patch;
            for key in path.split('/').skip(1) {
                slot = &mut slot[key];
            }
            *slot = change.after.pointer(path).cloned().unwrap_or(Value::Null);
        }
        let mut store = ParamStore::new(self.doc.params.clone(), self.doc.source.kind);
        match store.apply_merge_patch(&patch, None, None, change.source) {
            Ok(_) => self.doc.params = store.get().clone(),
            Err(e) => tracing::error!(error = %e, "change not applied to the sidecar"),
        }
        self.doc.history.record(
            &ParamChangeLite {
                changed_paths: change.changed_paths.clone(),
                before: change.before.clone(),
                after: change.after.clone(),
                label: change.label.clone(),
                coalesce_key: change.coalesce_key.clone(),
                source: match change.source {
                    ChangeSource::Ui => "ui",
                    ChangeSource::Undo => "undo",
                    ChangeSource::Redo => "redo",
                    ChangeSource::Preset => "preset",
                    ChangeSource::Auto => "auto",
                    ChangeSource::Snapshot => "snapshot",
                    ChangeSource::Reset => "reset",
                },
            },
            Instant::now(),
        );
    }
}

fn fresh_doc(source: SourceInfo) -> SidecarDoc {
    SidecarDoc {
        raw: json!({"app": {"name": "LiteRAW Studio", "version": env!("CARGO_PKG_VERSION")}}),
        schema_version_on_disk: SIDECAR_SCHEMA_VERSION,
        process_version: PROCESS_VERSION,
        params: DevelopParams::defaults_for(source.kind),
        source,
        meta: Meta::default(),
        history: History::default(),
        snapshots: Vec::new(),
    }
}

/// The params of a newer sidecar that this build understands, for display only (REQ-P13-06).
fn readable_params(path: &Path, kind: SourceKind) -> DevelopParams {
    let mut bytes = Vec::new();
    let read =
        std::fs::File::open(path).and_then(|f| f.take(MAX_SIDECAR_BYTES).read_to_end(&mut bytes));
    let doc: Value = read
        .ok()
        .and_then(|_| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();

    let mut sparse = doc["params"].as_object().cloned().unwrap_or_default();
    for key in ["masks", "retouch", "heal"] {
        if let Some(v) = doc.get(key) {
            sparse.insert(key.to_owned(), v.clone());
        }
    }
    let mut store = ParamStore::new(DevelopParams::defaults_for(kind), kind);
    for (key, v) in &sparse {
        apply_readable(&mut store, &mut vec![key], v);
    }
    store.get().clone()
}

/// Applies `v` at `keys`; if it is refused, tries its members one by one.
fn apply_readable<'a>(store: &mut ParamStore, keys: &mut Vec<&'a str>, v: &'a Value) {
    let patch = keys.iter().rev().fold(v.clone(), |v, key| {
        Value::Object(Map::from_iter([((*key).to_owned(), v)]))
    });
    if store
        .apply_merge_patch(&patch, None, None, ChangeSource::Ui)
        .is_ok()
    {
        return;
    }
    for (key, v) in v.as_object().into_iter().flatten() {
        keys.push(key);
        apply_readable(store, keys, v);
        keys.pop();
    }
}
