//! Export presets (REQ-P12-24, REQ-P12-27). Built-ins ship in `resources/`; a user preset is
//! `<dir>/<id>.json` where `dir` = `%APPDATA%/LiteRAW/export-presets` (DEC-132).

use crate::ipc::error::{ErrorCode, IpcError};
use literaw_core::error::CoreError;
use literaw_io::export::{ExportSettings, Violation, validate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

const BUILTIN_JSON: &str = include_str!("../../resources/export-presets.default.json");
const FILE_VERSION: u64 = 1;
/// Untrusted user files: refuse anything larger before parsing.
const MAX_FILE_BYTES: u64 = 64 * 1024;

#[derive(Serialize, Deserialize, Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PresetEntry {
    pub id: String,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_key: Option<String>,
    pub settings: ExportSettings,
}

#[derive(Deserialize)]
struct BuiltinFile {
    presets: Vec<PresetEntry>,
}

/// The five shipped presets, validated against the settings schema.
///
/// # Errors
/// `E_UNKNOWN` if the bundled resource is malformed (a build defect).
pub fn builtin_presets() -> Result<Vec<PresetEntry>, IpcError> {
    let file: BuiltinFile =
        serde_json::from_str(BUILTIN_JSON).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    for p in &file.presets {
        validate::validate(&p.settings, false).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    }
    Ok(file.presets)
}

/// Built-ins first, then user presets sorted by id. Broken user files are skipped (logged).
///
/// # Errors
/// I/O errors other than a missing directory.
pub fn list(dir: &Path) -> Result<Vec<PresetEntry>, IpcError> {
    let mut out = builtin_presets()?;
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(io_err(e)),
    };
    let mut ids: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
        .collect();
    ids.sort();
    for id in ids {
        match load(dir, &id) {
            Ok(preset) => out.push(preset),
            Err(e) => tracing::warn!(code = ?e.code, "skipping invalid export preset file"),
        }
    }
    Ok(out)
}

/// One user preset, validated. Corrupt JSON or schema violations give `E_PRESET_INVALID`.
///
/// # Errors
/// `E_PRESET_INVALID{reason, pointer}`, `E_NOT_FOUND`, or I/O errors.
pub fn load(dir: &Path, id: &str) -> Result<PresetEntry, IpcError> {
    if !valid_id(id) {
        return Err(invalid("id", "/id"));
    }
    let path = dir.join(format!("{id}.json"));
    if fs::metadata(&path).map_err(io_err)?.len() > MAX_FILE_BYTES {
        return Err(invalid("size", ""));
    }
    let bytes = fs::read(&path).map_err(io_err)?;
    parse_file(&bytes, id)
}

/// Writes a user preset atomically (`<id>.json.tmp` → rename). Overwrites an existing one.
///
/// # Errors
/// `E_PRESET_INVALID` for a bad id, a built-in id, or invalid settings; I/O errors otherwise.
pub fn save(dir: &Path, entry: PresetEntry) -> Result<PresetEntry, IpcError> {
    if !valid_id(&entry.id) {
        return Err(invalid("id", "/id"));
    }
    if entry.builtin || is_builtin(&entry.id)? {
        return Err(invalid("builtin", "/id"));
    }
    validate::validate(&entry.settings, false).map_err(|vs| first_violation(&vs))?;
    let body = json!({ "version": FILE_VERSION, "id": entry.id, "settings": entry.settings });
    let bytes = serde_json::to_vec_pretty(&body).map_err(|_| invalid("type", ""))?;
    fs::create_dir_all(dir).map_err(io_err)?;
    write_atomic(&dir.join(format!("{}.json", entry.id)), &bytes)?;
    Ok(PresetEntry {
        builtin: false,
        name_key: None,
        ..entry
    })
}

/// Deletes a user preset. Built-ins cannot be deleted.
///
/// # Errors
/// `E_INVALID_ARG` for a built-in, `E_NOT_FOUND` when missing, `E_PRESET_INVALID` for a bad id.
pub fn delete(dir: &Path, id: &str) -> Result<(), IpcError> {
    if !valid_id(id) {
        return Err(invalid("id", "/id"));
    }
    if is_builtin(id)? {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("reason", "builtin"));
    }
    fs::remove_file(dir.join(format!("{id}.json"))).map_err(io_err)
}

/// Remembers the last settings the dialog used (REQ-P12-27).
///
/// # Errors
/// I/O errors while writing.
pub fn remember_last(path: &Path, settings: &ExportSettings) -> Result<(), IpcError> {
    let bytes = serde_json::to_vec_pretty(settings).map_err(|_| invalid("type", ""))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_err)?;
    }
    write_atomic(path, &bytes)
}

/// Last settings, migrated from the pre-1.0 `strip_gps` shape. `None` when never saved.
///
/// # Errors
/// `E_PRESET_INVALID` for a corrupt file; the caller falls back to defaults.
pub fn load_last(path: &Path) -> Result<Option<ExportSettings>, IpcError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(e)),
    };
    let mut value: Value = serde_json::from_slice(&bytes).map_err(|_| invalid("json", ""))?;
    migrate_legacy(&mut value);
    parse_settings(&value).map(Some)
}

/// `strip_gps: true` → `metadata.policy = allExceptGps`, `false` → `all`. A non-boolean value
/// counts as `true`, so GPS is stripped when unsure.
fn migrate_legacy(value: &mut Value) {
    let Some(obj) = value.as_object_mut() else {
        return;
    };
    let Some(strip) = obj.remove("strip_gps") else {
        return;
    };
    if !obj.contains_key("metadata") {
        let policy = if strip.as_bool() == Some(false) {
            "all"
        } else {
            "allExceptGps"
        };
        obj.insert("metadata".into(), json!({ "policy": policy }));
    }
}

fn parse_file(bytes: &[u8], id: &str) -> Result<PresetEntry, IpcError> {
    let mut value: Value = serde_json::from_slice(bytes).map_err(|_| invalid("json", ""))?;
    let obj = value.as_object_mut().ok_or_else(|| invalid("type", ""))?;
    if obj.get("version").and_then(Value::as_u64) != Some(FILE_VERSION) {
        return Err(invalid("version", "/version"));
    }
    if obj.get("id").and_then(Value::as_str) != Some(id) {
        return Err(invalid("id", "/id"));
    }
    let mut settings = obj
        .remove("settings")
        .ok_or_else(|| invalid("required", "/settings"))?;
    migrate_legacy(&mut settings);
    Ok(PresetEntry {
        id: id.to_owned(),
        builtin: false,
        name_key: None,
        settings: parse_settings(&settings)?,
    })
}

fn parse_settings(value: &Value) -> Result<ExportSettings, IpcError> {
    validate::parse(value, false).map_err(|vs| first_violation(&vs))
}

fn first_violation(violations: &[Violation]) -> IpcError {
    let (reason, pointer) = violations
        .first()
        .map_or(("type", ""), |v| (v.reason, v.path.as_str()));
    invalid(reason, pointer)
}

fn invalid(reason: &str, pointer: &str) -> IpcError {
    IpcError::new(ErrorCode::PresetInvalid)
        .with_param("reason", reason)
        .with_param("pointer", pointer)
}

fn is_builtin(id: &str) -> Result<bool, IpcError> {
    Ok(builtin_presets()?.iter().any(|p| p.id == id))
}

/// Lowercase ASCII letters, digits, `-`, `_`; starts with a letter or digit; at most 64 bytes.
/// This keeps the id a single safe file name.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Write to `<path>.tmp`, fsync, then rename over `path`.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), IpcError> {
    let tmp = path.with_extension("json.tmp");
    let result = fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(io_err)
}

fn io_err(e: std::io::Error) -> IpcError {
    IpcError::from(CoreError::Io(e))
}
