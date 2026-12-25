//! History patch ops and undo/redo stack (REQ-P13-17, -18, -20): an RFC 6902 subset over the
//! document `Value` with 800 ms coalescing (3 s for keyed presets), no-op dropping, 16 MB RAM budget, and persistence.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use super::doc::ROOT_SECTIONS;
use super::{
    BATCH_PASTE_LABEL_KEY, EntrySource, History, HistoryEntry, PatchOp, SidecarDoc, SidecarError,
    params_as_doc_value, params_from_doc_value, patch_err_to_sidecar,
};

/// Coalesce window for consecutive edits sharing a key or path set (REQ-P13-18).
pub const COALESCE_WINDOW: Duration = Duration::from_millis(800);
/// Maximum in-memory history budget per session (REQ-P13-20).
pub const HISTORY_RAM_BYTES: usize = 16 * 1024 * 1024;
/// Minimum retained entries when within the RAM budget (REQ-P13-20).
pub const HISTORY_MIN_ENTRIES: usize = 1_000;
/// Default number of entries persisted to the sidecar (REQ-P13-20).
pub const HISTORY_PERSIST_DEFAULT: usize = 50;
/// Maximum number of entries persisted to the sidecar (REQ-P13-20, `sidecar.schema.json`).
pub const HISTORY_PERSIST_MAX: usize = 200;

/// Outcome of [`History::record`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordResult {
    /// A new entry was appended (cutting any redo branch).
    Appended,
    /// Merged into the tip entry within [`COALESCE_WINDOW`].
    Coalesced,
    /// The change was empty or coalescing cancelled out the tip entry back to its prior value.
    DroppedNoop,
    /// Ignored because `source` is `undo`/`redo` or unknown (REQ-P13-17).
    Ignored,
}

/// A `ParamChange` (SPEC-P02) reduced to what History needs.
#[derive(Debug, Clone)]
pub struct ParamChangeLite {
    /// JSON Pointers into the params.
    pub changed_paths: Vec<String>,
    /// Sparse params holding the changed paths; an absent path means "default".
    pub before: Value,
    pub after: Value,
    pub label: Option<String>,
    pub coalesce_key: Option<String>,
    pub source: &'static str,
}

#[derive(Debug, thiserror::Error)]
pub enum PatchError {
    #[error("path {0}")]
    Path(String),
    #[error("old mismatch at {0}")]
    OldMismatch(String),
}

impl PatchOp {
    #[must_use]
    pub fn inverse(&self) -> PatchOp {
        match self.clone() {
            PatchOp::Add { path, value } => PatchOp::Remove { path, old: value },
            PatchOp::Remove { path, old } => PatchOp::Add { path, value: old },
            PatchOp::Replace { path, value, old } => PatchOp::Replace {
                path,
                value: old,
                old: value,
            },
        }
    }

    #[must_use]
    pub fn path(&self) -> &str {
        match self {
            PatchOp::Add { path, .. }
            | PatchOp::Remove { path, .. }
            | PatchOp::Replace { path, .. } => path,
        }
    }
}

/// The ops that undo `ops`: each one inverted, in reverse order.
#[must_use]
pub fn inverse_ops(ops: &[PatchOp]) -> Vec<PatchOp> {
    ops.iter().rev().map(PatchOp::inverse).collect()
}

/// Ops with document-relative paths: `/masks`, `/retouch`, `/heal` sit at the root, the rest
/// under `/params` (Q-P13-04).
#[must_use]
pub fn ops_from_change(change: &ParamChangeLite) -> Vec<PatchOp> {
    change
        .changed_paths
        .iter()
        .filter_map(|p| {
            let section = p.split('/').nth(1).unwrap_or_default();
            let path = if ROOT_SECTIONS.contains(&section) {
                p.clone()
            } else {
                format!("/params{p}")
            };
            match (change.before.pointer(p), change.after.pointer(p)) {
                (None, Some(v)) => Some(PatchOp::Add {
                    path,
                    value: v.clone(),
                }),
                (Some(o), None) => Some(PatchOp::Remove {
                    path,
                    old: o.clone(),
                }),
                (Some(o), Some(v)) if o != v => Some(PatchOp::Replace {
                    path,
                    value: v.clone(),
                    old: o.clone(),
                }),
                _ => None,
            }
        })
        .collect()
}

/// Applies `ops` in order, all or nothing. With `verify_old`, a document that no longer matches
/// an op's `old` (or already has the key an `add` creates) is an error.
///
/// The document is sparse: `add` creates missing parent objects and `remove` drops the ones it
/// empties, except `/params`.
///
/// # Errors
/// [`PatchError`] naming the offending path; `doc` is then unchanged.
pub fn apply_ops(doc: &mut Value, ops: &[PatchOp], verify_old: bool) -> Result<(), PatchError> {
    let mut next = doc.clone();
    for op in ops {
        let path = op.path();
        let tokens: Vec<String> = path
            .strip_prefix('/')
            .ok_or_else(|| PatchError::Path(path.to_owned()))?
            .split('/')
            .map(|t| t.replace("~1", "/").replace("~0", "~"))
            .collect();
        apply_at(&mut next, &tokens, op, verify_old, true)?;
    }
    *doc = next;
    Ok(())
}

fn apply_at(
    node: &mut Value,
    tokens: &[String],
    op: &PatchOp,
    verify: bool,
    is_root: bool,
) -> Result<(), PatchError> {
    let bad = || PatchError::Path(op.path().to_owned());
    let stale = || PatchError::OldMismatch(op.path().to_owned());
    let (key, rest) = tokens.split_first().ok_or_else(bad)?;

    if !rest.is_empty() {
        let child = match node {
            Value::Object(map) if matches!(op, PatchOp::Add { .. }) => Some(
                map.entry(key.as_str())
                    .or_insert_with(|| Value::Object(Map::new())),
            ),
            Value::Object(map) => map.get_mut(key),
            Value::Array(items) => key.parse::<usize>().ok().and_then(|i| items.get_mut(i)),
            _ => None,
        };
        apply_at(child.ok_or_else(bad)?, rest, op, verify, false)?;
        if matches!(op, PatchOp::Remove { .. })
            && !(is_root && key == "params")
            && let Value::Object(map) = node
            && map
                .get(key)
                .and_then(Value::as_object)
                .is_some_and(Map::is_empty)
        {
            map.remove(key);
        }
        return Ok(());
    }

    match node {
        Value::Object(map) => match op {
            PatchOp::Add { value, .. } => {
                if verify && map.contains_key(key) {
                    return Err(stale());
                }
                map.insert(key.clone(), value.clone());
            }
            PatchOp::Remove { old, .. } => {
                if map.get(key).ok_or_else(bad)? != old && verify {
                    return Err(stale());
                }
                map.remove(key);
            }
            PatchOp::Replace { value, old, .. } => {
                let slot = map.get_mut(key).ok_or_else(bad)?;
                if verify && slot != old {
                    return Err(stale());
                }
                slot.clone_from(value);
            }
        },
        Value::Array(items) => {
            let i: usize = key.parse().map_err(|_| bad())?;
            match op {
                PatchOp::Add { value, .. } => {
                    if i > items.len() {
                        return Err(bad());
                    }
                    items.insert(i, value.clone());
                }
                PatchOp::Remove { old, .. } => {
                    if items.get(i).ok_or_else(bad)? != old && verify {
                        return Err(stale());
                    }
                    items.remove(i);
                }
                PatchOp::Replace { value, old, .. } => {
                    let slot = items.get_mut(i).ok_or_else(bad)?;
                    if verify && slot != old {
                        return Err(stale());
                    }
                    slot.clone_from(value);
                }
            }
        }
        _ => return Err(bad()),
    }
    Ok(())
}

impl History {
    /// Creates an empty history stack with the default 16 MB RAM budget.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty history stack with a custom RAM budget in bytes.
    #[must_use]
    pub fn with_ram_budget(max_bytes: usize) -> Self {
        Self {
            ram_budget: Some(max_bytes),
            ..Self::default()
        }
    }

    /// Number of entries currently applied (`0` = state before the first retained entry).
    #[must_use]
    pub fn head(&self) -> usize {
        self.head.min(self.entries.len())
    }

    /// Total number of retained entries (applied + redo).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no entries are retained.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns `true` if there is at least one entry that can be undone.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.head() > 0
    }

    /// Returns `true` if there is at least one entry that can be redone.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.head() < self.entries.len()
    }

    /// Approximate in-memory size of all retained entries in bytes.
    #[must_use]
    pub fn approx_bytes(&self) -> usize {
        if self.bytes == 0 && !self.entries.is_empty() {
            self.entries.iter().map(entry_approx_bytes).sum()
        } else {
            self.bytes
        }
    }

    /// Records a [`ParamChangeLite`] (REQ-P13-17, -18, -20).
    ///
    /// - Ignores `undo`/`redo` and unknown sources.
    /// - Drops empty (no-op) diffs without touching the redo branch.
    /// - Coalesces into the tip entry when `head == len` and the key (or path set) matches within
    ///   [`COALESCE_WINDOW`]; drops the tip entry if coalescing cancels it out to a no-op.
    /// - Cuts the redo branch when recording below the tip.
    /// - Evicts the oldest entries when [`approx_bytes`](Self::approx_bytes) exceeds the RAM budget.
    pub fn record(&mut self, change: &ParamChangeLite, now: Instant) -> RecordResult {
        self.record_with_label_params(change, None, now)
    }

    /// Like [`Self::record`], carrying optional History label arguments (CHG-0056).
    pub fn record_with_label_params(
        &mut self,
        change: &ParamChangeLite,
        label_params: Option<&Map<String, Value>>,
        now: Instant,
    ) -> RecordResult {
        let Some(source) = parse_source(change.source) else {
            return RecordResult::Ignored;
        };
        let new_ops = ops_from_change(change);
        if new_ops.is_empty() {
            return RecordResult::DroppedNoop;
        }

        self.ensure_runtime_state();

        // Coalesce only when at the tip (`head == len`, no redo branch ahead).
        if self.head == self.entries.len()
            && let Some(last) = self.entries.back()
            // A new explicit application starts its own A/B pair, even for the same preset.
            && !(source == EntrySource::Preset && change.label.as_deref() == Some("common.history.preset_apply"))
            && can_coalesce(last, source, change.coalesce_key.as_deref(), &new_ops, now)
        {
            let merged = merge_patches(&last.patch, &new_ops);
            if merged.is_empty() {
                if let Some(popped) = self.entries.pop_back() {
                    self.bytes = self.bytes.saturating_sub(popped.approx_bytes);
                    self.head = self.head.saturating_sub(1);
                }
                return RecordResult::DroppedNoop;
            }
            if let Some(last_mut) = self.entries.back_mut() {
                let old_bytes = last_mut.approx_bytes;
                last_mut.patch = merged;
                if let Some(params) = label_params {
                    last_mut.label_params = Some(params.clone());
                }
                last_mut.last_update = Some(now);
                last_mut.t = now_rfc3339_utc();
                let new_bytes = entry_approx_bytes(last_mut);
                last_mut.approx_bytes = new_bytes;
                self.bytes = self
                    .bytes
                    .saturating_sub(old_bytes)
                    .saturating_add(new_bytes);
            }
            self.evict_over_budget();
            return RecordResult::Coalesced;
        }

        let label_key = change
            .label
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default_label_key(source))
            .to_owned();

        self.append(HistoryEntry {
            i: self.next_i,
            t: now_rfc3339_utc(),
            label_key,
            label_params: label_params.cloned(),
            source,
            coalesce_key: change.coalesce_key.clone(),
            batch_id: None,
            patch: new_ops,
            extra: Map::new(),
            last_update: Some(now),
            approx_bytes: 0,
        });
        RecordResult::Appended
    }

    fn append(&mut self, mut entry: HistoryEntry) {
        // Cut redo branch when recording behind the tip.
        while self.entries.len() > self.head {
            if let Some(dropped) = self.entries.pop_back() {
                self.bytes = self.bytes.saturating_sub(dropped.approx_bytes);
            }
        }

        self.next_i = self.next_i.saturating_add(1);
        let size = entry_approx_bytes(&entry);
        entry.approx_bytes = size;
        self.entries.push_back(entry);
        self.bytes = self.bytes.saturating_add(size);
        self.head = self.entries.len();

        self.evict_over_budget();
    }

    /// Undoes one entry and returns the inverse ops to apply to the document.
    pub fn undo(&mut self) -> Option<Vec<PatchOp>> {
        self.head = self.head.min(self.entries.len());
        if self.head == 0 {
            return None;
        }
        self.head -= 1;
        self.entries.get(self.head).map(|e| inverse_ops(&e.patch))
    }

    /// Redoes one entry and returns the forward ops to apply to the document.
    pub fn redo(&mut self) -> Option<Vec<PatchOp>> {
        self.head = self.head.min(self.entries.len());
        let ops = self.entries.get(self.head)?.patch.clone();
        self.head += 1;
        Some(ops)
    }

    /// Moves `head` to `index` (`0..=len`) and returns the ordered ops to reach that state.
    ///
    /// Returns `None` if `index` is out of bounds or already equals `head`.
    pub fn goto(&mut self, index: usize) -> Option<Vec<PatchOp>> {
        self.head = self.head.min(self.entries.len());
        if index > self.entries.len() || index == self.head {
            return None;
        }
        let mut ops = Vec::new();
        while self.head > index {
            self.head -= 1;
            if let Some(entry) = self.entries.get(self.head) {
                ops.extend(inverse_ops(&entry.patch));
            }
        }
        while self.head < index {
            if let Some(entry) = self.entries.get(self.head) {
                ops.extend(entry.patch.iter().cloned());
            }
            self.head += 1;
        }
        Some(ops)
    }

    /// Returns `(head, entries, truncated_before)` trimmed to at most `n` entries (clamped to
    /// [`HISTORY_PERSIST_MAX`]) around `head`, keeping at most `n / 2` redo entries when possible
    /// (REQ-P13-20, plan §2.4).
    #[must_use]
    pub fn persisted(&self, n: usize) -> (usize, Vec<HistoryEntry>, usize) {
        let len = self.entries.len();
        let head = self.head.min(len);
        let prior = usize::try_from(self.truncated_before.unwrap_or(0)).unwrap_or(usize::MAX);
        let cap = n.min(HISTORY_PERSIST_MAX);

        if cap == 0 {
            return (0, Vec::new(), prior.saturating_add(len));
        }
        if len <= cap {
            return (head, self.entries.iter().cloned().collect(), prior);
        }

        let avail_redo = len - head;
        let target_redo = avail_redo.min(cap / 2);
        let (start, end) = if head < cap - target_redo {
            (0, cap)
        } else {
            let end = head + target_redo;
            (end - cap, end)
        };
        let kept = self
            .entries
            .iter()
            .skip(start)
            .take(end - start)
            .cloned()
            .collect();
        (head - start, kept, prior.saturating_add(start))
    }

    /// Builds a [`History`] ready to store in `SidecarDoc::history` for the given persist limit.
    ///
    /// When `n == 0` (or the history is empty), returns [`History::default()`] so `SidecarDoc`
    /// omits the `"history"` section completely (AC-P13-16).
    #[must_use]
    pub fn persisted_history(&self, n: usize) -> Self {
        if n == 0 || self.entries.is_empty() {
            return Self::default();
        }
        let (head, entries, truncated_before) = self.persisted(n);
        Self {
            head,
            entries: entries.into(),
            truncated_before: (truncated_before > 0)
                .then(|| u64::try_from(truncated_before).unwrap_or(u64::MAX)),
            extra: self.extra.clone(),
            ..Self::default()
        }
    }

    fn ensure_runtime_state(&mut self) {
        self.head = self.head.min(self.entries.len());
        if self.next_i == 0 {
            let max_i = self.entries.iter().map(|e| e.i).max().unwrap_or(0);
            self.next_i = max_i.saturating_add(1).max(1);
        }
        if !self.entries.is_empty() && self.bytes == 0 {
            let mut total = 0usize;
            for entry in &mut self.entries {
                if entry.approx_bytes == 0 {
                    entry.approx_bytes = entry_approx_bytes(entry);
                }
                total = total.saturating_add(entry.approx_bytes);
            }
            self.bytes = total;
        }
    }

    fn evict_over_budget(&mut self) {
        let budget = self.ram_budget.unwrap_or(HISTORY_RAM_BYTES);
        while self.bytes > budget && self.entries.len() > 1 {
            let Some(popped) = self.entries.pop_front() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(popped.approx_bytes);
            self.head = self.head.saturating_sub(1);
            let prev = self.truncated_before.unwrap_or(0);
            self.truncated_before = Some(prev.saturating_add(1));
        }
    }
}

impl SidecarDoc {
    /// Validates a batch patch and records it as a single, non-coalescing History entry.
    ///
    /// # Errors
    /// Returns a sidecar error for an empty batch ID, a stale or invalid patch, or invalid params.
    pub fn apply_history_batch(
        &mut self,
        patch: Vec<PatchOp>,
        batch_id: &str,
    ) -> Result<(), SidecarError> {
        if batch_id.is_empty() {
            return Err(SidecarError::Corrupt("empty batch_id"));
        }
        if patch.is_empty() {
            return Ok(());
        }
        let mut clean = params_as_doc_value(self);
        apply_ops(&mut clean, &patch, true).map_err(|e| patch_err_to_sidecar(&e))?;
        self.params = params_from_doc_value(&clean, self.source.kind)?;
        self.history.ensure_runtime_state();
        self.history.append(HistoryEntry {
            i: self.history.next_i,
            t: now_rfc3339_utc(),
            label_key: BATCH_PASTE_LABEL_KEY.to_owned(),
            label_params: None,
            source: EntrySource::Ui,
            coalesce_key: None,
            batch_id: Some(batch_id.to_owned()),
            patch,
            extra: Map::new(),
            last_update: None,
            approx_bytes: 0,
        });
        self.meta.last_batch_id = Some(batch_id.to_owned());
        Ok(())
    }
}

fn parse_source(source: &str) -> Option<EntrySource> {
    match source {
        "ui" => Some(EntrySource::Ui),
        "preset" => Some(EntrySource::Preset),
        "auto" => Some(EntrySource::Auto),
        "reset" => Some(EntrySource::Reset),
        "snapshot" => Some(EntrySource::Snapshot),
        _ => None,
    }
}

fn default_label_key(source: EntrySource) -> &'static str {
    match source {
        EntrySource::Ui => "common.history.merged",
        EntrySource::Preset => "common.history.preset_apply",
        EntrySource::Auto => "common.history.auto_tone",
        EntrySource::Reset => "common.history.reset_all",
        EntrySource::Snapshot => "common.history.snapshot_restore",
    }
}

fn can_coalesce(
    last: &HistoryEntry,
    source: EntrySource,
    coalesce_key: Option<&str>,
    new_ops: &[PatchOp],
    now: Instant,
) -> bool {
    if last.source != source {
        return false;
    }
    let window = if source == EntrySource::Preset && coalesce_key.is_some() {
        Duration::from_secs(3)
    } else {
        COALESCE_WINDOW
    };
    let within_window = last
        .last_update
        .and_then(|prev| now.checked_duration_since(prev))
        .is_some_and(|dt| dt <= window);
    if !within_window {
        return false;
    }
    let key_match = match (last.coalesce_key.as_deref(), coalesce_key) {
        (Some(a), Some(b)) => a == b,
        (None, None) => {
            !matches!(source, EntrySource::Snapshot | EntrySource::Reset)
                && same_path_set(&last.patch, new_ops)
        }
        _ => false,
    };
    key_match && !has_path_overlap(&last.patch, new_ops)
}

fn same_path_set(a: &[PatchOp], b: &[PatchOp]) -> bool {
    a.iter().all(|x| b.iter().any(|y| x.path() == y.path()))
        && b.iter().all(|y| a.iter().any(|x| x.path() == y.path()))
}

fn has_path_overlap(a: &[PatchOp], b: &[PatchOp]) -> bool {
    a.iter()
        .any(|x| b.iter().any(|y| paths_overlap(x.path(), y.path())))
}

fn paths_overlap(a: &str, b: &str) -> bool {
    a != b
        && (a.strip_prefix(b).is_some_and(|r| r.starts_with('/'))
            || b.strip_prefix(a).is_some_and(|r| r.starts_with('/')))
}

fn merge_patches(existing: &[PatchOp], incoming: &[PatchOp]) -> Vec<PatchOp> {
    let mut out = existing.to_vec();
    for next in incoming {
        if let Some(pos) = out.iter().position(|op| op.path() == next.path()) {
            match compose_op(&out[pos], next) {
                Some(combined) => out[pos] = combined,
                None => {
                    out.remove(pos);
                }
            }
        } else {
            out.push(next.clone());
        }
    }
    out
}

/// Composes two sequential ops targeting the same path; returns `None` if they cancel out.
fn compose_op(first: &PatchOp, second: &PatchOp) -> Option<PatchOp> {
    let path = first.path().to_owned();
    match (first, second) {
        (PatchOp::Add { .. }, PatchOp::Add { value, .. } | PatchOp::Replace { value, .. }) => {
            Some(PatchOp::Add {
                path,
                value: value.clone(),
            })
        }
        (PatchOp::Add { .. }, PatchOp::Remove { .. }) => None,
        (PatchOp::Replace { old, .. } | PatchOp::Remove { old, .. }, PatchOp::Remove { .. }) => {
            Some(PatchOp::Remove {
                path,
                old: old.clone(),
            })
        }
        (
            PatchOp::Replace { old, .. } | PatchOp::Remove { old, .. },
            PatchOp::Add { value, .. } | PatchOp::Replace { value, .. },
        ) => {
            if value == old {
                None
            } else {
                Some(PatchOp::Replace {
                    path,
                    value: value.clone(),
                    old: old.clone(),
                })
            }
        }
    }
}

fn entry_approx_bytes(entry: &HistoryEntry) -> usize {
    std::mem::size_of::<HistoryEntry>()
        + entry.t.len()
        + entry.label_key.len()
        + entry.coalesce_key.as_ref().map_or(0, String::len)
        + entry.batch_id.as_ref().map_or(0, String::len)
        + entry.label_params.as_ref().map_or(0, map_bytes)
        + map_bytes(&entry.extra)
        + entry.patch.iter().map(patch_op_bytes).sum::<usize>()
}

fn patch_op_bytes(op: &PatchOp) -> usize {
    std::mem::size_of::<PatchOp>()
        + match op {
            PatchOp::Add { path, value } => path.len() + value_bytes(value),
            PatchOp::Remove { path, old } => path.len() + value_bytes(old),
            PatchOp::Replace { path, value, old } => {
                path.len() + value_bytes(value) + value_bytes(old)
            }
        }
}

fn map_bytes(map: &Map<String, Value>) -> usize {
    map.iter()
        .map(|(k, v)| k.len() + std::mem::size_of::<String>() + value_bytes(v))
        .sum()
}

fn value_bytes(v: &Value) -> usize {
    std::mem::size_of::<Value>()
        + match v {
            Value::Null | Value::Bool(_) | Value::Number(_) => 0,
            Value::String(s) => s.len(),
            Value::Array(arr) => arr.iter().map(value_bytes).sum(),
            Value::Object(map) => map_bytes(map),
        }
}

pub(super) fn now_rfc3339_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let sod = secs % 86_400;
    let hour = sod / 3_600;
    let min = (sod % 3_600) / 60;
    let sec = sod % 60;

    // Howard Hinnant's civil_from_days (proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = u64::try_from(z.rem_euclid(146_097)).unwrap_or(0);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).unwrap_or(0) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

#[cfg(test)]
mod preset_tests {
    use super::*;
    use serde_json::json;

    // TC-INT-PRESET-001 — sliding window, including the exact boundary (CHG-0056).
    #[test]
    fn preset_amount_window() {
        let mut history = History::new();
        let start = Instant::now();
        for (ms, a, b, count) in [
            (0, 0, 80, 1),
            (1000, 80, 60, 1),
            (3000, 60, 40, 1),
            (7000, 40, 30, 2),
            (10000, 30, 25, 2),
            (13001, 25, 10, 3),
        ] {
            let labels = json!({"amount": b});
            history.record_with_label_params(
                &ParamChangeLite {
                    changed_paths: vec!["/vibrance".into()],
                    before: json!({"vibrance":a}),
                    after: json!({"vibrance":b}),
                    label: None,
                    coalesce_key: Some("preset:hash".into()),
                    source: "preset",
                },
                labels.as_object(),
                start + Duration::from_millis(ms),
            );
            assert_eq!(history.len(), count, "{ms}");
            assert_eq!(
                history.entries[count - 1].label_params.as_ref(),
                labels.as_object()
            );
            if ms == 3000 {
                assert!(matches!(&history.entries[0].patch[0],
                    PatchOp::Replace { old, value, .. } if *old == 0 && *value == 40));
            }
        }
    }
}
