//! `models migrate-v2` (CHG-0034): a text edit, so key order and layout survive.
use serde_json::Value;
use std::path::Path;

use super::v2_missing;
use crate::rules::Rules;
use crate::{Diagnostic, Level};

/// Returns the v2 text and one warning per shipping entry that needs manual fields.
pub fn migrate_v2(lock: &Path, raw: &str) -> Result<(String, Vec<Diagnostic>), String> {
    let doc: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    if !matches!(
        doc.get("schema_version").and_then(Value::as_u64),
        Some(1 | 2)
    ) {
        return Err("schema_version must be 1 or 2".into());
    }
    let no_key = || "cannot locate \"schema_version\" in the text".to_string();
    let key = raw.find("\"schema_version\"").ok_or_else(no_key)?;
    let digit = key + raw[key..].find(['1', '2']).ok_or_else(no_key)?;
    let mut out = raw.to_string();
    out.replace_range(digit..=digit, "2");
    if doc.get("lock_seq").is_none() {
        let indent = &raw[raw[..key].rfind('\n').map_or(0, |i| i + 1)..key];
        let sep = if !indent.is_empty() && indent.trim().is_empty() {
            format!("\n{indent}")
        } else {
            " ".into()
        };
        out.insert_str(digit + 1, &format!(",{sep}\"lock_seq\": 1"));
    }
    let new: Value = serde_json::from_str(&out).map_err(|e| e.to_string())?;
    if new["schema_version"] != 2 || new.get("lock_seq").is_none() {
        return Err("text edit did not produce a v2 lock".into());
    }

    let rules = Rules::embedded()?;
    let todo = new["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["ship"] == true)
        .filter_map(|m| {
            let missing = v2_missing(m);
            (!missing.is_empty()).then(|| {
                let id = m["id"].as_str().unwrap_or("?");
                let msg = format!("{id}: fill in by hand: {}", missing.join(", "));
                let mut d = Diagnostic::new(&rules, "MODEL_IO_MISSING", lock, 1, msg);
                d.level = Level::Warn;
                d
            })
        })
        .collect();
    Ok((out, todo))
}
