//! History patch ops (REQ-P13-17): an RFC 6902 subset over the document `Value`.

use serde_json::{Map, Value};

use super::PatchOp;
use super::doc::ROOT_SECTIONS;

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

    fn path(&self) -> &str {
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
