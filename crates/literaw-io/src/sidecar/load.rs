//! Reading a sidecar (SPEC-P13 plan §2.2): size/depth limits, migration, lenient params
//! (REQ-P13-08) and the changed-source check (REQ-P13-16). Never renames or writes files.

use std::{
    collections::HashSet,
    io::Read as _,
    path::{Path, PathBuf},
};

use literaw_core::params::{DevelopParams, ParamError, SourceKind};
use serde::Deserialize as _;
use serde_json::{Map, Value};

use super::doc::ROOT_SECTIONS;
use super::{
    SidecarDoc, SidecarError, SourceInfo, backup_path, check_max_version, migrate_to_current,
};
use crate::sidecar::SIDECAR_SCHEMA_VERSION;

/// REQ-P13-26.
pub const MAX_SIDECAR_BYTES: u64 = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 64;

/// Non-blocking findings; `path` is a JSON Pointer relative to the params.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadWarning {
    Clamped { path: String },
    DroppedInvalid { path: String },
    SourceChanged,
    UnknownFieldsKept { count: usize },
}

#[derive(Debug, Clone)]
pub struct Loaded {
    pub doc: SidecarDoc,
    pub migrated_from: Option<u32>,
    pub warnings: Vec<LoadWarning>,
}

/// Loads the sidecar at `path` for an image with the given hash and size; `None` if there is none.
///
/// # Errors
/// [`SidecarError::Read`] on I/O failure, [`SidecarError::Newer`] for a newer schema, and
/// [`SidecarError::Corrupt`] (or `Json`) if the file cannot be used.
pub fn load(path: &Path, fast_hash: &str, size: u64) -> Result<Option<Loaded>, SidecarError> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(SidecarError::Read(e.kind())),
    };
    let mut bytes = Vec::new();
    file.take(MAX_SIDECAR_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| SidecarError::Read(e.kind()))?;
    if bytes.len() as u64 > MAX_SIDECAR_BYTES {
        return Err(SidecarError::Corrupt("too_large"));
    }
    // serde_json's own recursion limit (128) bounds the parse; ours is checked afterwards.
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| SidecarError::Corrupt("json"))?;
    if too_deep(&value, MAX_DEPTH) {
        return Err(SidecarError::Corrupt("too_deep"));
    }

    check_max_version(&value, SIDECAR_SCHEMA_VERSION)?;
    let (raw, migrated_from) = migrate_to_current(value).map_err(|e| {
        tracing::warn!(error = %e, "sidecar migration failed");
        SidecarError::Corrupt("migration")
    })?;

    let source = SourceInfo::deserialize(&raw["source"])?;
    let mut warnings = Vec::new();
    let params = lenient_params(&raw, source.kind, &mut warnings)?;

    // The strict view gets the repaired params; `raw` keeps the original (unknown fields).
    let mut clean = raw.clone();
    if let Some(root) = clean.as_object_mut() {
        let mut sparse = params.to_sparse_json(source.kind);
        for key in ROOT_SECTIONS {
            root.remove(key);
            if let Some(v) = sparse.as_object_mut().and_then(|m| m.remove(key)) {
                root.insert(key.to_owned(), v);
            }
        }
        root.insert("params".to_owned(), sparse);
    }
    let mut doc = SidecarDoc::from_value(clean)?;
    doc.raw = raw;
    doc.schema_version_on_disk = migrated_from.unwrap_or(SIDECAR_SCHEMA_VERSION);

    if doc.source.fast_hash != fast_hash {
        fast_hash.clone_into(&mut doc.source.fast_hash);
        doc.source.size = size;
        warnings.push(LoadWarning::SourceChanged);
    }
    Ok(Some(Loaded {
        doc,
        migrated_from,
        warnings,
    }))
}

/// [`load`] of the sidecar beside the image, or of its fallback copy if that one is absent (REQ-P13-24).
///
/// # Errors
/// Same as [`load`] for whichever file is read.
pub fn load_with_fallback(
    path: &Path,
    fallback: &Path,
    fast_hash: &str,
    size: u64,
) -> Result<Option<Loaded>, SidecarError> {
    match load(path, fast_hash, size)? {
        Some(loaded) => Ok(Some(loaded)),
        None => load(fallback, fast_hash, size),
    }
}

/// Result of [`load_recovering`]; `loaded: None` means the caller starts from defaults.
#[derive(Debug, Clone)]
pub struct Recovered {
    pub loaded: Option<Loaded>,
    pub from_bak: bool,
    /// Where the broken file was moved to (`<sidecar>.corrupt-<stamp>`), if it was broken.
    pub corrupt: Option<PathBuf>,
}

/// [`load`] with REQ-P13-07 recovery: a corrupt sidecar is renamed to `<sidecar>.corrupt-<stamp>`
/// (never deleted), then `<sidecar>.bak` is tried; if that is unusable too, the caller gets defaults.
/// `stamp` is the `yyyymmddTHHMMSS` time chosen by the caller.
///
/// # Errors
/// Same as [`load`] for a healthy file; [`SidecarError::Read`] if the rename fails.
pub fn load_recovering(
    path: &Path,
    fast_hash: &str,
    size: u64,
    stamp: &str,
) -> Result<Recovered, SidecarError> {
    match load(path, fast_hash, size) {
        Err(SidecarError::Corrupt(reason)) => {
            tracing::warn!(reason, "sidecar corrupt, moving it aside");
            let corrupt = corrupt_name(path, stamp);
            std::fs::rename(path, &corrupt).map_err(|e| SidecarError::Read(e.kind()))?;
            let (loaded, from_bak) = match load(&backup_path(path), fast_hash, size) {
                Ok(Some(l)) => (Some(l), true),
                _ => (None, false),
            };
            Ok(Recovered {
                loaded,
                from_bak,
                corrupt: Some(corrupt),
            })
        }
        other => Ok(Recovered {
            loaded: other?,
            from_bak: false,
            corrupt: None,
        }),
    }
}

/// `<path>.corrupt-<stamp>`, with `-n` appended on a clash so no earlier copy is overwritten.
fn corrupt_name(path: &Path, stamp: &str) -> PathBuf {
    let mut base = path.as_os_str().to_owned();
    base.push(format!(".corrupt-{stamp}"));
    let mut candidate = PathBuf::from(base.clone());
    let mut n = 1;
    while candidate.exists() {
        let mut next = base.clone();
        next.push(format!("-{n}"));
        candidate = PathBuf::from(next);
        n += 1;
    }
    candidate
}

fn too_deep(v: &Value, left: usize) -> bool {
    let mut children: Box<dyn Iterator<Item = &Value>> = match v {
        Value::Array(a) => Box::new(a.iter()),
        Value::Object(m) => Box::new(m.values()),
        _ => return false,
    };
    left == 0 || children.any(|c| too_deep(c, left - 1))
}

/// State of one lenient merge of the on-disk params over the defaults.
struct Merge {
    default: Value,
    merged: Value,
    unknown: usize,
}

impl Merge {
    fn walk(&mut self, sparse: &Map<String, Value>, prefix: &str, out: &mut Vec<LoadWarning>) {
        for (key, v) in sparse {
            let path = format!("{prefix}/{key}");
            // A key containing `/` or `~` would be read as a pointer; no real param has one.
            let known = self
                .default
                .pointer(&path)
                .filter(|_| !key.contains(['/', '~']));
            let Some(slot) = known else {
                self.unknown += 1;
                continue;
            };
            if slot.is_object() {
                if let Some(m) = v.as_object() {
                    self.walk(m, &path, out);
                } else {
                    dropped(path, out);
                }
                continue;
            }
            // Type check this leaf alone against the defaults.
            let mut trial = self.default.clone();
            set(&mut trial, &path, v.clone());
            if DevelopParams::deserialize(&trial).is_ok() {
                set(&mut self.merged, &path, v.clone());
            } else {
                dropped(path, out);
            }
        }
    }
}

fn set(root: &mut Value, path: &str, v: Value) {
    if let Some(slot) = root.pointer_mut(path) {
        *slot = v;
    }
}

fn dropped(path: String, out: &mut Vec<LoadWarning>) {
    tracing::warn!(path = %path, "sidecar param invalid, using default");
    out.push(LoadWarning::DroppedInvalid { path });
}

fn lenient_params(
    raw: &Value,
    kind: SourceKind,
    out: &mut Vec<LoadWarning>,
) -> Result<DevelopParams, SidecarError> {
    let mut sparse = match &raw["params"] {
        Value::Null => Map::new(),
        Value::Object(m) => m.clone(),
        _ => return Err(SidecarError::Corrupt("params")),
    };
    // masks/retouch/heal hold user work: a wrong shape is corrupt, never silently defaulted.
    let default = serde_json::to_value(DevelopParams::defaults_for(kind))?;
    for key in ROOT_SECTIONS {
        if sparse.contains_key(key) {
            return Err(SidecarError::Corrupt("root section inside params"));
        }
        let v = &raw[key];
        if v.is_null() {
            continue;
        }
        let mut trial = default.clone();
        if let (Some(into), Some(from)) = (trial[key].as_object_mut(), v.as_object()) {
            for (k, v) in from {
                if let Some(slot) = into.get_mut(k) {
                    slot.clone_from(v);
                }
            }
        } else {
            trial[key] = v.clone();
        }
        // serde would also accept an array for a struct, hence the shape check.
        if default[key].is_object() != v.is_object() || DevelopParams::deserialize(&trial).is_err()
        {
            return Err(SidecarError::Corrupt("masks/retouch/heal"));
        }
        sparse.insert(key.to_owned(), v.clone());
    }

    let mut m = Merge {
        merged: default.clone(),
        default,
        unknown: 0,
    };
    m.walk(&sparse, "", out);
    if m.unknown > 0 {
        out.push(LoadWarning::UnknownFieldsKept { count: m.unknown });
    }

    // Repair range/constraint errors one at a time on the whole document (crop needs that).
    let mut clamped = HashSet::new();
    let mut reset = HashSet::new();
    loop {
        let params = DevelopParams::deserialize(&m.merged)?;
        let Err(err) = params.validate() else {
            return Ok(params);
        };
        let (path, range) = match err {
            ParamError::Range { path, min, max } => (path, Some((min, max))),
            ParamError::NonFinite { path }
            | ParamError::Type { path, .. }
            | ParamError::UnknownPath { path }
            | ParamError::Constraint { path, .. } => (path, None),
        };
        if ["/masks", "/retouch", "/heal"]
            .iter()
            .any(|s| path.starts_with(s))
        {
            return Err(SidecarError::Corrupt("masks/retouch/heal"));
        }
        if let Some((min, max)) = range
            && clamped.insert(path.clone())
            && clamp(&mut m.merged, &path, min, max)
        {
            tracing::warn!(path = %path, "sidecar param out of range, clamped");
            out.push(LoadWarning::Clamped { path });
            continue;
        }
        // Closest ancestor that exists in the defaults (array items do not).
        let mut target = path.as_str();
        while m.default.pointer(target).is_none() {
            target = target.rsplit_once('/').map_or("", |(parent, _)| parent);
        }
        let Some(def) = m.default.pointer(target).cloned() else {
            return Err(SidecarError::Corrupt("params"));
        };
        if target.is_empty() || !reset.insert(target.to_owned()) {
            return Err(SidecarError::Corrupt("params"));
        }
        set(&mut m.merged, target, def);
        dropped(target.to_owned(), out);
    }
}

/// Clamps the number at `path`, keeping integers integral. `false` if nothing changed.
#[allow(clippy::cast_possible_truncation)] // schema bounds of integer leaves are small integers
fn clamp(root: &mut Value, path: &str, min: f64, max: f64) -> bool {
    let Some(slot) = root.pointer_mut(path) else {
        return false;
    };
    let Some(old) = slot.as_f64() else {
        return false;
    };
    let new = old.clamp(min, max);
    #[allow(clippy::float_cmp)] // clamp returns the input bit-for-bit when in range
    if new == old {
        return false;
    }
    *slot = if slot.is_f64() {
        Value::from(new)
    } else {
        Value::from(new as i64)
    };
    true
}
