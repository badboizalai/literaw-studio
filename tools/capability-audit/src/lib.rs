//! Standalone audit of the main-window capability (REQ-F04-14, AC-F04-11).
//! Parses source text only, so it needs no Tauri link (works on hosts without webkit).
use serde_json::Value;

/// Non-command permissions the webview may hold (minimal plugin set).
const ALLOWED_OTHER: &[&str] = &[
    "core:default",
    "dialog:allow-open",
    "dialog:allow-save",
    "updater:default",
];

#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    #[error("capability JSON không hợp lệ: {0}")]
    Json(#[from] serde_json::Error),
    #[error("không tìm thấy {0}")]
    Missing(&'static str),
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Violation {
    #[error("permission bị cấm: {0}")]
    Forbidden(String),
    #[error("permission ngoài allowlist: {0}")]
    NotAllowed(String),
    #[error("build.rs app manifest lệch collect_commands!: {0:?} vs {1:?}")]
    ManifestMismatch(Vec<String>, Vec<String>),
}

/// Items between `open` and the next closing bracket, as sorted bare identifiers.
fn list_after(src: &str, open: &str) -> Option<Vec<String>> {
    let rest = &src[src.find(open)? + open.len()..];
    let body = &rest[..rest.find(']')?];
    let mut v: Vec<String> = body
        .split(',')
        .map(|s| s.trim().trim_matches('"'))
        .map(|s| s.rsplit("::").next().unwrap_or(s).to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    v.sort();
    Some(v)
}

/// Audit `capabilities/main.json` against the command list in `ipc/mod.rs` and `build.rs`.
///
/// # Errors
/// Returns [`AuditError`] when sources cannot be parsed.
pub fn audit(mod_rs: &str, build_rs: &str, cap_json: &str) -> Result<Vec<Violation>, AuditError> {
    let commands =
        list_after(mod_rs, "collect_commands![").ok_or(AuditError::Missing("collect_commands!"))?;
    let manifest =
        list_after(build_rs, ".commands(&[").ok_or(AuditError::Missing("AppManifest::commands"))?;
    let cap: Value = serde_json::from_str(cap_json)?;
    let mut out = Vec::new();
    if commands != manifest {
        out.push(Violation::ManifestMismatch(manifest, commands.clone()));
    }
    let allowed: Vec<String> = commands
        .iter()
        .map(|c| format!("allow-{}", c.replace('_', "-")))
        .collect();
    let perms = cap
        .get("permissions")
        .and_then(Value::as_array)
        .ok_or(AuditError::Missing("permissions"))?;
    for p in perms.iter().filter_map(|p| {
        p.as_str()
            .or_else(|| p.get("identifier").and_then(Value::as_str))
    }) {
        if p.starts_with("fs:") || p.starts_with("shell:") {
            out.push(Violation::Forbidden(p.to_owned()));
        } else if !allowed.iter().any(|a| a == p) && !ALLOWED_OTHER.contains(&p) {
            out.push(Violation::NotAllowed(p.to_owned()));
        }
    }
    Ok(out)
}
