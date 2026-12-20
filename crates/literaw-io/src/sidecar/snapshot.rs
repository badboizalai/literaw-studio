//! Snapshot CRUD, restore as an undoable History entry, and "Về ảnh gốc" reset
//! (REQ-P13-21, REQ-P13-22, AC-P13-17).

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use literaw_core::params::{DevelopParams, ParamError, SourceKind};
use serde_json::{Map, Value};

use super::doc::ROOT_SECTIONS;
use super::history::now_rfc3339_utc;
use super::{
    ParamChangeLite, PatchError, PatchOp, RecordResult, SidecarDoc, Snapshot, SnapshotState,
    apply_ops,
};

/// Maximum number of inline snapshots per image (REQ-P13-21, AC-P13-17).
pub const MAX_SNAPSHOTS: usize = 20;
/// History label key for restoring a snapshot (plan §2.5).
pub const SNAPSHOT_RESTORE_LABEL: &str = "common.history.snapshot_restore";
/// History label key for "Về ảnh gốc" (`dev_reset_params{scope:'all'}`).
pub const RESET_ALL_LABEL: &str = "common.history.reset_all";

static SNAPSHOT_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("too many snapshots (max {max})")]
    LimitExceeded { max: usize },
    #[error("snapshot name must not be empty")]
    EmptyName,
    #[error("snapshot not found: {0}")]
    NotFound(String),
    #[error("params: {0}")]
    Params(#[from] ParamError),
    #[error("patch: {0}")]
    Patch(#[from] PatchError),
}

impl SnapshotState {
    /// Captures sparse `params`, `masks`, `retouch`, and `heal` from `DevelopParams`
    /// (REQ-P13-21, REQ-P13-32).
    #[must_use]
    pub fn from_params(params: &DevelopParams, kind: SourceKind) -> Self {
        let mut sparse = match params.to_sparse_json(kind) {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        let masks = sparse.remove("masks").unwrap_or(Value::Null);
        let retouch = sparse.remove("retouch").unwrap_or(Value::Null);
        let heal = sparse.remove("heal").unwrap_or(Value::Null);
        let params_val = if sparse.is_empty() {
            Value::Null
        } else {
            Value::Object(sparse)
        };
        Self {
            params: params_val,
            masks,
            retouch,
            heal,
            extra: Map::new(),
        }
    }

    /// Reconstructs `DevelopParams` from this sparse snapshot state.
    ///
    /// # Errors
    /// Returns [`ParamError`] if the stored state cannot be deserialized into `DevelopParams`.
    pub fn to_params(&self, kind: SourceKind) -> Result<DevelopParams, ParamError> {
        let mut merged = match &self.params {
            Value::Object(map) => map.clone(),
            _ => Map::new(),
        };
        for (key, val) in [
            ("masks", &self.masks),
            ("retouch", &self.retouch),
            ("heal", &self.heal),
        ] {
            if !val.is_null() {
                merged.insert(key.to_owned(), val.clone());
            }
        }
        DevelopParams::from_sparse_json(&Value::Object(merged), kind)
    }

    /// Builds a document-shaped JSON object (`/params`, `/masks`, `/retouch`, `/heal`)
    /// suitable for [`apply_ops`].
    #[must_use]
    fn to_doc_value(&self) -> Value {
        let mut doc = Map::new();
        let params_obj = match &self.params {
            Value::Object(map) => Value::Object(map.clone()),
            _ => Value::Object(Map::new()),
        };
        doc.insert("params".to_owned(), params_obj);
        if !self.masks.is_null() {
            doc.insert("masks".to_owned(), self.masks.clone());
        }
        if !self.retouch.is_null() {
            doc.insert("retouch".to_owned(), self.retouch.clone());
        }
        if !self.heal.is_null() {
            doc.insert("heal".to_owned(), self.heal.clone());
        }
        Value::Object(doc)
    }

    fn from_doc_value(doc: &Value) -> Self {
        let map = doc.as_object();
        let params = map
            .and_then(|m| m.get("params"))
            .filter(|v| v.as_object().is_some_and(|o| !o.is_empty()))
            .cloned()
            .unwrap_or(Value::Null);
        let masks = map
            .and_then(|m| m.get("masks"))
            .cloned()
            .unwrap_or(Value::Null);
        let retouch = map
            .and_then(|m| m.get("retouch"))
            .cloned()
            .unwrap_or(Value::Null);
        let heal = map
            .and_then(|m| m.get("heal"))
            .cloned()
            .unwrap_or(Value::Null);
        Self {
            params,
            masks,
            retouch,
            heal,
            extra: Map::new(),
        }
    }
}

impl SidecarDoc {
    /// Creates a new inline snapshot of the current edit state (REQ-P13-21).
    ///
    /// # Errors
    /// Returns [`SnapshotError::EmptyName`] if `name` is blank, or
    /// [`SnapshotError::LimitExceeded`] when [`MAX_SNAPSHOTS`] (20) are already stored.
    pub fn create_snapshot(&mut self, name: &str) -> Result<&Snapshot, SnapshotError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(SnapshotError::EmptyName);
        }
        if self.snapshots.len() >= MAX_SNAPSHOTS {
            return Err(SnapshotError::LimitExceeded { max: MAX_SNAPSHOTS });
        }
        let snap = Snapshot {
            id: next_snapshot_id(),
            name: trimmed.to_owned(),
            created: now_rfc3339_utc(),
            state: SnapshotState::from_params(&self.params, self.source.kind),
            extra: Map::new(),
        };
        self.snapshots.push(snap);
        self.snapshots
            .last()
            .ok_or_else(|| SnapshotError::NotFound(String::new()))
    }

    /// Returns all snapshots on this sidecar in creation order.
    #[must_use]
    pub fn list_snapshots(&self) -> &[Snapshot] {
        &self.snapshots
    }

    /// Renames an existing snapshot by `id`.
    ///
    /// # Errors
    /// Returns [`SnapshotError::EmptyName`] if `new_name` is blank, or
    /// [`SnapshotError::NotFound`] if no snapshot has `id`.
    pub fn rename_snapshot(&mut self, id: &str, new_name: &str) -> Result<(), SnapshotError> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err(SnapshotError::EmptyName);
        }
        let snap = self
            .snapshots
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| SnapshotError::NotFound(id.to_owned()))?;
        trimmed.clone_into(&mut snap.name);
        Ok(())
    }

    /// Deletes an existing snapshot by `id`.
    ///
    /// # Errors
    /// Returns [`SnapshotError::NotFound`] if no snapshot has `id`.
    pub fn delete_snapshot(&mut self, id: &str) -> Result<(), SnapshotError> {
        let pos = self
            .snapshots
            .iter()
            .position(|s| s.id == id)
            .ok_or_else(|| SnapshotError::NotFound(id.to_owned()))?;
        self.snapshots.remove(pos);
        Ok(())
    }

    /// Restores a snapshot as a single undoable History entry with `source: "snapshot"`
    /// (REQ-P13-21, AC-P13-17).
    ///
    /// # Errors
    /// Returns [`SnapshotError::NotFound`] if `id` does not exist, or [`SnapshotError::Params`]
    /// if the snapshot state cannot be decoded.
    pub fn restore_snapshot(
        &mut self,
        id: &str,
        now: Instant,
    ) -> Result<RecordResult, SnapshotError> {
        let state = self
            .snapshots
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| SnapshotError::NotFound(id.to_owned()))?
            .state
            .clone();
        let target = state.to_params(self.source.kind)?;
        Ok(self.replace_params_with_history(target, "snapshot", SNAPSHOT_RESTORE_LABEL, now))
    }

    /// Resets `params`, `masks`, `retouch`, and `heal` to defaults ("Về ảnh gốc") as a single
    /// undoable History entry while keeping `snapshots` and `meta` untouched (REQ-P13-22).
    ///
    /// # Errors
    /// Currently infallible; returns `Result` for symmetry with [`Self::restore_snapshot`].
    pub fn reset_to_original(&mut self, now: Instant) -> Result<RecordResult, SnapshotError> {
        let target = DevelopParams::defaults_for(self.source.kind);
        Ok(self.replace_params_with_history(target, "reset", RESET_ALL_LABEL, now))
    }

    /// Undoes one History entry and updates `self.params`. Returns `Ok(false)` when at the bottom
    /// of the stack.
    ///
    /// # Errors
    /// Returns [`SnapshotError::Patch`] or [`SnapshotError::Params`] if the patch cannot be
    /// applied to the current state.
    pub fn undo(&mut self) -> Result<bool, SnapshotError> {
        let Some(ops) = self.history.undo() else {
            return Ok(false);
        };
        self.apply_history_ops(&ops)?;
        Ok(true)
    }

    /// Redoes one History entry and updates `self.params`. Returns `Ok(false)` when at the tip.
    ///
    /// # Errors
    /// Returns [`SnapshotError::Patch`] or [`SnapshotError::Params`] if the patch cannot be
    /// applied to the current state.
    pub fn redo(&mut self) -> Result<bool, SnapshotError> {
        let Some(ops) = self.history.redo() else {
            return Ok(false);
        };
        self.apply_history_ops(&ops)?;
        Ok(true)
    }

    fn apply_history_ops(&mut self, ops: &[PatchOp]) -> Result<(), SnapshotError> {
        let mut doc_val = SnapshotState::from_params(&self.params, self.source.kind).to_doc_value();
        apply_ops(&mut doc_val, ops, true)?;
        let next_state = SnapshotState::from_doc_value(&doc_val);
        self.params = next_state.to_params(self.source.kind)?;
        Ok(())
    }

    fn replace_params_with_history(
        &mut self,
        target: DevelopParams,
        source: &'static str,
        label_key: &str,
        now: Instant,
    ) -> RecordResult {
        let before = self.params.to_sparse_json(self.source.kind);
        let after = target.to_sparse_json(self.source.kind);
        let changed_paths = diff_sparse_paths(&before, &after);
        let change = ParamChangeLite {
            changed_paths,
            before,
            after,
            label: Some(label_key.to_owned()),
            coalesce_key: None,
            source,
        };
        let res = self.history.record(&change, now);
        self.params = target;
        res
    }
}

fn next_snapshot_id() -> String {
    let seq = SNAPSHOT_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("snap-{nanos:x}-{seq}")
}

/// Computes JSON Pointers for every differing leaf (or whole root section) between two sparse
/// `DevelopParams` JSON objects.
fn diff_sparse_paths(before: &Value, after: &Value) -> Vec<String> {
    let mut paths = BTreeSet::new();
    collect_diff_paths("", before, after, &mut paths);
    paths.into_iter().collect()
}

fn collect_diff_paths(prefix: &str, before: &Value, after: &Value, out: &mut BTreeSet<String>) {
    if before == after {
        return;
    }
    // Root sections (`masks`, `retouch`, `heal`) are replaced as a unit so arrays/nested objects
    // diff cleanly and invert cleanly via `apply_ops`.
    let section = prefix.split('/').nth(1).unwrap_or_default();
    if !prefix.is_empty() && ROOT_SECTIONS.contains(&section) {
        out.insert(prefix.to_owned());
        return;
    }
    match (before, after) {
        (Value::Object(b), Value::Object(a)) => {
            for k in b.keys().chain(a.keys()) {
                let escaped = k.replace('~', "~0").replace('/', "~1");
                let child = format!("{prefix}/{escaped}");
                match (b.get(k), a.get(k)) {
                    (Some(bv), Some(av)) => collect_diff_paths(&child, bv, av, out),
                    (Some(_), None) | (None, Some(_)) => {
                        out.insert(child);
                    }
                    (None, None) => {}
                }
            }
        }
        _ if !prefix.is_empty() => {
            out.insert(prefix.to_owned());
        }
        _ => {}
    }
}
