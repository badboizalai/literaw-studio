//! `models`: license/integrity gate for `models/models.lock.json` (Constitution 8.3, REQ-F00-15/16).
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

use crate::rules::Rules;
use crate::{Diagnostic, Level};

mod migrate;
pub use migrate::migrate_v2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Dev,
    Release,
}

#[derive(Debug, Default, Serialize)]
pub struct Manifest {
    pub profile: String,
    pub resources: Vec<Resource>,
    pub excluded: Vec<Excluded>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Resource {
    pub id: String,
    pub version: String,
    pub files: Vec<Value>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Excluded {
    pub id: String,
    pub reason: String,
}

fn line_of(raw: &str, id: &str) -> usize {
    let needle = format!("\"id\": \"{id}\"");
    raw.lines()
        .position(|l| l.contains(&needle))
        .map_or(1, |i| i + 1)
}

/// What a shipping v2 entry still lacks (CHG-0034).
fn v2_missing(m: &Value) -> Vec<&'static str> {
    let mut out: Vec<_> = ["io", "requirements", "pre_post_impl"]
        .into_iter()
        .filter(|k| m.get(k).is_none())
        .collect();
    let located =
        |f: &Value| f.get("url_path").is_some() || f.get("bundled") == Some(&Value::Bool(true));
    if m.get("files")
        .and_then(Value::as_array)
        .is_some_and(|f| !f.iter().all(located))
    {
        out.push("files[].url_path or bundled=true");
    }
    out
}

/// Validate a lock file. Returns diagnostics and the (profile-filtered) resources manifest.
#[must_use]
pub fn models(
    lock: &Path,
    schema: &Path,
    licenses_dir: &Path,
    profile: Profile,
) -> (Vec<Diagnostic>, Manifest) {
    let mut d = Vec::new();
    let mut manifest = Manifest {
        profile: if profile == Profile::Release {
            "release"
        } else {
            "dev"
        }
        .into(),
        ..Manifest::default()
    };
    let Ok(rules) = Rules::embedded() else {
        return (d, manifest);
    };
    let raw = match std::fs::read_to_string(lock) {
        Ok(r) => r,
        Err(e) => {
            d.push(Diagnostic::new(
                &rules,
                "MODEL_SCHEMA",
                lock,
                1,
                format!("cannot read lock file: {e}"),
            ));
            return (d, manifest);
        }
    };
    let Ok(doc) = serde_json::from_str::<Value>(&raw) else {
        d.push(Diagnostic::new(
            &rules,
            "MODEL_SCHEMA",
            lock,
            1,
            "lock file is not valid JSON",
        ));
        return (d, manifest);
    };
    let empty = Vec::new();
    let models = doc
        .get("models")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut flagged = vec![false; models.len()];
    let version = doc.get("schema_version").and_then(Value::as_u64);
    if profile == Profile::Release && version == Some(1) {
        d.push(Diagnostic::new(
            &rules,
            "MODEL_SCHEMA",
            lock,
            1,
            "release profile needs schema_version 2 (run `speclint models migrate-v2`)",
        ));
    }

    for (i, m) in models.iter().enumerate() {
        let id = m.get("id").and_then(Value::as_str).unwrap_or("?");
        let ln = line_of(&raw, id);
        let verdict = m.get("verdict").and_then(Value::as_str).unwrap_or("");
        let ship = m.get("ship").and_then(Value::as_bool).unwrap_or(false);
        let dev_only = m.get("dev_only").and_then(Value::as_bool).unwrap_or(false);
        let has_approval = m.get("approval").is_some_and(|a| {
            a.get("by").is_some() && a.get("on").is_some() && a.get("ref").is_some()
        });
        let mut err = |code: &str, msg: String, d: &mut Vec<Diagnostic>| {
            flagged[i] = true;
            d.push(Diagnostic::new(
                &rules,
                code,
                lock,
                ln,
                format!("{id}: {msg}"),
            ));
        };
        for k in ["code", "weights", "dataset"] {
            let lic = m.get("licenses").and_then(|l| l.get(k));
            let ok = lic.is_some_and(|l| {
                l.get("id").is_some()
                    && l.get("evidence")
                        .and_then(Value::as_array)
                        .is_some_and(|e| !e.is_empty())
            });
            if !ok {
                err(
                    "MODEL_LICENSE_MISSING",
                    format!("licenses.{k} missing (or without evidence) — {k}"),
                    &mut d,
                );
            }
        }
        if m.get("source").and_then(|s| s.get("url")).is_none()
            || m.get("files")
                .and_then(Value::as_array)
                .is_none_or(|f| f.iter().any(|x| x.get("sha256").is_none()))
        {
            err(
                "MODEL_LICENSE_MISSING",
                "source or sha256 missing".into(),
                &mut d,
            );
        }
        if verdict == "RED" {
            err("MODEL_RED", "verdict RED present in lock".into(), &mut d);
        }
        if verdict == "YELLOW" && !has_approval {
            if ship {
                err(
                    "MODEL_UNAPPROVED",
                    "YELLOW with ship=true needs approval{by,on,ref}".into(),
                    &mut d,
                );
            } else if dev_only {
                let mut w = Diagnostic::new(
                    &rules,
                    "MODEL_UNAPPROVED",
                    lock,
                    ln,
                    format!("{id}: YELLOW dev_only without approval (never packaged)"),
                );
                w.level = Level::Warn;
                d.push(w);
            }
        }
        if let Some(files) = m.get("notice_files").and_then(Value::as_array) {
            for nf in files.iter().filter_map(Value::as_str) {
                if !licenses_dir.join(id).join(nf).exists() {
                    err(
                        "MODEL_NOTICE_MISSING",
                        format!(
                            "notice file '{nf}' not found under {}/{id}/",
                            licenses_dir.display()
                        ),
                        &mut d,
                    );
                }
            }
        }
        let missing = v2_missing(m);
        if version == Some(2) && ship && !missing.is_empty() {
            err(
                "MODEL_IO_MISSING",
                format!("ship=true lacks {}", missing.join(", ")),
                &mut d,
            );
        }
        // Packaging eligibility.
        let eligible =
            ship && !dev_only && (verdict == "GREEN" || (verdict == "YELLOW" && has_approval));
        if profile == Profile::Release && ship && !eligible {
            err(
                "MODEL_SHIP_NOT_ALLOWED",
                "ship=true but dev_only or verdict not GREEN / YELLOW+approval".into(),
                &mut d,
            );
        }
        if eligible {
            manifest.resources.push(Resource {
                id: id.to_string(),
                version: m
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                files: m
                    .get("files")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            });
        } else {
            let reason = if dev_only {
                "dev_only"
            } else if !ship {
                "ship=false"
            } else {
                "not eligible"
            };
            manifest.excluded.push(Excluded {
                id: id.to_string(),
                reason: reason.into(),
            });
        }
    }

    // JSON Schema (skip entries already reported by a specific semantic rule).
    match std::fs::read_to_string(schema)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    {
        None => d.push(Diagnostic::new(
            &rules,
            "MODEL_SCHEMA",
            schema,
            1,
            "cannot load JSON schema",
        )),
        Some(sv) => match jsonschema::validator_for(&sv) {
            Err(e) => d.push(Diagnostic::new(
                &rules,
                "MODEL_SCHEMA",
                schema,
                1,
                format!("invalid schema: {e}"),
            )),
            Ok(v) => {
                for e in v.iter_errors(&doc) {
                    let path = e.instance_path().to_string();
                    let idx = path
                        .strip_prefix("/models/")
                        .and_then(|r| r.split('/').next())
                        .and_then(|n| n.parse::<usize>().ok());
                    if idx.is_some_and(|i| flagged.get(i).copied().unwrap_or(false)) {
                        continue;
                    }
                    let ln = idx
                        .and_then(|i| models.get(i))
                        .and_then(|m| m.get("id"))
                        .and_then(Value::as_str)
                        .map_or(1, |id| line_of(&raw, id));
                    d.push(Diagnostic::new(
                        &rules,
                        "MODEL_SCHEMA",
                        lock,
                        ln,
                        format!("{path}: {e}"),
                    ));
                }
            }
        },
    }
    (d, manifest)
}
