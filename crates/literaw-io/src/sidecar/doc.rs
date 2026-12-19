//! Typed view of a v3 sidecar. Unknown fields are kept at every level (REQ-P13-04).
//! `masks`/`retouch`/`heal` live at the document root but inside `DevelopParams` in memory
//! (DEC-160); their envelopes are the params/2 ones.

use std::collections::VecDeque;
use std::time::Instant;

use literaw_core::params::{DevelopParams, ParamError, SourceKind};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use super::SIDECAR_SCHEMA_VERSION;

/// Root sections that are part of `DevelopParams` in memory.
pub(super) const ROOT_SECTIONS: [&str; 3] = ["masks", "retouch", "heal"];
const SCHEMA_URL: &str = "https://literaw.app/schema/sidecar/3.json";

type Extra = Map<String, Value>;

#[derive(Debug, thiserror::Error)]
pub enum SidecarError {
    #[error("newer schema v{0}")]
    Newer(u32),
    #[error("corrupt: {0}")]
    Corrupt(&'static str),
    #[error("read: {0:?}")]
    Read(std::io::ErrorKind),
    #[error("write: {0:?}")]
    Write(std::io::ErrorKind),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("params: {0}")]
    Params(#[from] ParamError),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceInfo {
    /// Basename only (REQ-P13-02).
    pub filename: String,
    pub size: u64,
    pub fast_hash: String,
    pub kind: SourceKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation: Option<u8>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub make: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    /// 0..=5; rejection is `Flag::Reject` (CHG-004).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flag: Option<Flag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_label: Option<ColorLabel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_batch_id: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Flag {
    Pick,
    Reject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorLabel {
    Red,
    Yellow,
    Green,
    Blue,
    Purple,
}

/// Face reference (REQ-P13-27). `legacy:k` with a null box only comes from `migrate_v1_to_v2`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceRef {
    pub face_id: String,
    pub bbox_norm: Option<[f32; 4]>,
}

/// AI mask reference (REQ-P13-28). `face_ref` is its sibling, never a member (DEC-151).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiMaskRef {
    pub task: AiTask,
    pub classes: Vec<String>,
    pub model: String,
    pub capability: AiCapability,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maskset_hash: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiTask {
    FaceParts,
    Person,
    Subject,
    Sky,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiCapability {
    Full,
    Lite,
    Cpu,
}

/// Copies fields of `raw` that the params model (`def`) does not know into `out` (REQ-P13-04).
fn keep_unknown(out: &mut Extra, raw: &Extra, def: &Extra) {
    for (k, v) in raw {
        match (def.get(k), v) {
            (None, _) => {
                out.insert(k.clone(), v.clone());
            }
            (Some(Value::Object(def)), Value::Object(raw)) => {
                let slot = out.entry(k.clone()).or_insert_with(|| Map::new().into());
                if let Value::Object(slot) = slot {
                    keep_unknown(slot, raw, def);
                    if slot.is_empty() {
                        out.remove(k);
                    }
                }
            }
            _ => {}
        }
    }
}

fn typed<T: DeserializeOwned>(v: &Value) -> Result<Option<T>, SidecarError> {
    Ok(Option::<T>::deserialize(v)?)
}

/// Typed `face_ref`/`ai` of a mask or retouch layer, enforcing REQ-P13-28 / DEC-151.
///
/// # Errors
/// Malformed `face_ref`/`ai`, `face_ref` inside `ai`, or `face_ref` missing/forbidden for the task.
pub fn ai_owner(owner: &Value) -> Result<(Option<FaceRef>, Option<AiMaskRef>), SidecarError> {
    let face_ref: Option<FaceRef> = typed(&owner["face_ref"])?;
    let ai: Option<AiMaskRef> = typed(&owner["ai"])?;
    if let Some(ai) = &ai {
        if ai.extra.contains_key("face_ref") {
            return Err(SidecarError::Corrupt("face_ref inside ai"));
        }
        if face_ref.is_some() != (ai.task == AiTask::FaceParts) {
            return Err(SidecarError::Corrupt("face_ref does not match ai.task"));
        }
    }
    Ok((face_ref, ai))
}

/// Undo/redo history stack (REQ-P13-17, -18, -20). Behaviour lives in `sidecar/history.rs`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct History {
    pub head: usize,
    pub entries: VecDeque<HistoryEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated_before: Option<u64>,
    #[serde(flatten)]
    pub extra: Extra,
    #[serde(skip)]
    pub(super) bytes: usize,
    #[serde(skip)]
    pub(super) next_i: u64,
    #[serde(skip)]
    pub(super) ram_budget: Option<usize>,
}

impl PartialEq for History {
    fn eq(&self, other: &Self) -> bool {
        self.head == other.head
            && self.entries == other.entries
            && self.truncated_before == other.truncated_before
            && self.extra == other.extra
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub i: u64,
    /// RFC 3339 UTC.
    pub t: String,
    pub label_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_params: Option<Extra>,
    pub source: EntrySource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coalesce_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch_id: Option<String>,
    pub patch: Vec<PatchOp>,
    #[serde(flatten)]
    pub extra: Extra,
    #[serde(skip)]
    pub last_update: Option<Instant>,
    #[serde(skip)]
    pub approx_bytes: usize,
}

impl PartialEq for HistoryEntry {
    fn eq(&self, other: &Self) -> bool {
        self.i == other.i
            && self.t == other.t
            && self.label_key == other.label_key
            && self.label_params == other.label_params
            && self.source == other.source
            && self.coalesce_key == other.coalesce_key
            && self.batch_id == other.batch_id
            && self.patch == other.patch
            && self.extra == other.extra
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntrySource {
    Ui,
    Preset,
    Auto,
    Reset,
    Snapshot,
}

/// RFC 6902 subset; `path` is relative to the document (`/params/…`, `/masks/…`, …).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum PatchOp {
    Add {
        path: String,
        value: Value,
    },
    Remove {
        path: String,
        old: Value,
    },
    Replace {
        path: String,
        value: Value,
        old: Value,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub name: String,
    pub created: String,
    pub state: SnapshotState,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SnapshotState {
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub params: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub masks: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub retouch: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub heal: Value,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A v3 sidecar: typed sections plus the original document for root-level unknown fields.
#[derive(Debug, Clone)]
pub struct SidecarDoc {
    pub raw: Value,
    pub schema_version_on_disk: u32,
    /// DRT/tone constant set; absent on disk = 1 (REQ-P13-43).
    pub process_version: u32,
    pub source: SourceInfo,
    pub meta: Meta,
    pub params: DevelopParams,
    pub history: History,
    pub snapshots: Vec<Snapshot>,
}

impl SidecarDoc {
    /// Strict view of an already-current document. Migration, lenient params and unknown param
    /// paths are the loader's job (T-P13-02/03).
    ///
    /// # Errors
    /// Newer or older version, invalid section, or a `source.filename` that is not a basename.
    pub fn from_value(raw: Value) -> Result<Self, SidecarError> {
        let version = raw["schema_version"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or(SidecarError::Corrupt("schema_version"))?;
        if version > SIDECAR_SCHEMA_VERSION {
            return Err(SidecarError::Newer(version));
        }
        if version < SIDECAR_SCHEMA_VERSION {
            return Err(SidecarError::Corrupt("needs migration"));
        }

        let source = SourceInfo::deserialize(&raw["source"])?;
        if source.filename.is_empty() || source.filename.contains(['/', '\\', ':']) {
            return Err(SidecarError::Corrupt("source.filename is not a basename"));
        }
        let meta: Meta = typed(&raw["meta"])?.unwrap_or_default();
        if meta.rating.is_some_and(|r| r > 5) {
            return Err(SidecarError::Corrupt("meta.rating"));
        }

        let mut sparse: Extra = typed(&raw["params"])?.unwrap_or_default();
        for key in ROOT_SECTIONS {
            if sparse.contains_key(key) {
                return Err(SidecarError::Corrupt("root section inside params"));
            }
            if let Some(v) = raw.get(key) {
                sparse.insert(key.to_owned(), v.clone());
            }
        }
        let params = DevelopParams::from_sparse_json(&Value::Object(sparse), source.kind)?;
        for owner in params.masks.iter().chain(&params.retouch.layers) {
            ai_owner(owner)?;
        }

        Ok(Self {
            schema_version_on_disk: version,
            process_version: typed(&raw["process_version"])?.unwrap_or(1),
            history: typed(&raw["history"])?.unwrap_or_default(),
            snapshots: typed(&raw["snapshots"])?.unwrap_or_default(),
            source,
            meta,
            params,
            raw,
        })
    }

    /// The document to write: typed sections over `raw`, empty sections omitted, `params` sparse.
    ///
    /// # Errors
    /// A section cannot be serialized.
    pub fn to_value(&self) -> Result<Value, SidecarError> {
        let mut out = self.raw.as_object().cloned().unwrap_or_default();
        let mut set = |key: &str, v: Option<Value>| match v {
            Some(v) => {
                out.insert(key.to_owned(), v);
            }
            None => {
                out.remove(key);
            }
        };

        let mut sparse = self.params.to_sparse_json(self.source.kind);
        let mut on_disk: Extra = typed(&self.raw["params"])?.unwrap_or_default();
        for key in ROOT_SECTIONS {
            if let Some(v) = self.raw.get(key) {
                on_disk.insert(key.to_owned(), v.clone());
            }
        }
        let def = serde_json::to_value(DevelopParams::defaults_for(self.source.kind))?;
        if let (Some(out), Some(def)) = (sparse.as_object_mut(), def.as_object()) {
            keep_unknown(out, &on_disk, def);
        }
        for key in ROOT_SECTIONS {
            set(key, sparse.as_object_mut().and_then(|m| m.remove(key)));
        }
        set(
            "params",
            Some(sparse).filter(|v| v.as_object().is_some_and(|m| !m.is_empty())),
        );
        set("$schema", Some(SCHEMA_URL.into()));
        set("schema_version", Some(SIDECAR_SCHEMA_VERSION.into()));
        set("process_version", Some(self.process_version.into()));
        set("source", Some(serde_json::to_value(&self.source)?));
        set(
            "meta",
            (self.meta != Meta::default())
                .then(|| serde_json::to_value(&self.meta))
                .transpose()?,
        );
        set(
            "history",
            (self.history != History::default())
                .then(|| serde_json::to_value(&self.history))
                .transpose()?,
        );
        set(
            "snapshots",
            (!self.snapshots.is_empty())
                .then(|| serde_json::to_value(&self.snapshots))
                .transpose()?,
        );
        Ok(Value::Object(out))
    }
}
