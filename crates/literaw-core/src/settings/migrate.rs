//! v1 -> v2 (REQ-U09-02, 06_DATA_MODEL §7.1).

use serde_json::{Map, Value, json};
use std::{fs, io, io::Write, path::Path};

#[derive(Debug, thiserror::Error)]
pub enum MigrateError {
    #[error("settings i/o: {0}")]
    Io(#[from] io::Error),
    #[error("settings json: {0}")]
    Json(#[from] serde_json::Error),
}

/// Rewrites a v1 document in place; returns `false` for any other version.
pub fn migrate_v1(doc: &mut Value) -> bool {
    let Some(root) = doc.as_object_mut() else {
        return false;
    };
    if root.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return false;
    }
    take(root, "color", "work_space");
    if let Some(v) = take(root, "performance", "gpu_adapter") {
        put(root, "gpu", "adapter", v);
    }
    if let Some(v) = take(root, "performance", "ai_provider") {
        put(root, "ai", "provider", v);
    }
    if let Some(v) = take(root, "paths", "cache_max_gb") {
        put(root, "cache", "thumbs_max_gb", v);
    }
    if let Some(on) = take(root, "tooltip", "enabled").and_then(|v| v.as_bool()) {
        put(
            root,
            "tooltip",
            "mode",
            json!(if on { "on" } else { "off" }),
        );
    }
    // Only the old default moves; a delay the user chose stays.
    if let Some(delay) = root.get_mut("tooltip").and_then(|t| t.get_mut("delay_ms"))
        && delay.as_u64() == Some(450)
    {
        *delay = json!(400);
    }
    root.insert("schema_version".into(), json!(2));
    true
}

fn take(root: &mut Map<String, Value>, block: &str, key: &str) -> Option<Value> {
    root.get_mut(block)?.as_object_mut()?.remove(key)
}

fn put(root: &mut Map<String, Value>, block: &str, key: &str, value: Value) {
    let target = root.entry(block).or_insert_with(|| json!({}));
    if let Some(target) = target.as_object_mut() {
        target.entry(key).or_insert(value);
    }
}

/// Migrates the file at `path` if it is v1, keeping the original as `<stem>.v1.bak`.
/// Each write is atomic, so an interrupted run leaves a complete v1 or v2 file.
///
/// # Errors
/// I/O failures, or a file that is not JSON (left untouched).
pub fn migrate_file(path: &Path) -> Result<bool, MigrateError> {
    let original = fs::read(path)?;
    let mut doc: Value = serde_json::from_slice(&original)?;
    if !migrate_v1(&mut doc) {
        return Ok(false);
    }
    write_atomic(&path.with_extension("v1.bak"), &original)?;
    write_atomic(path, &serde_json::to_vec_pretty(&doc)?)?;
    Ok(true)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)
}
