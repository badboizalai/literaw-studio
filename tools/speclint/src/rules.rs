//! Loading of `speclint.rules.yaml`.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

use crate::Level;

const EMBEDDED: &str = include_str!("../speclint.rules.yaml");

#[derive(Debug, Deserialize)]
pub struct Rules {
    pub statuses: BTreeMap<String, serde_norway::Value>,
    pub files: Vec<FileRule>,
    pub id_sources: BTreeMap<String, serde_norway::Value>,
    pub rules: BTreeMap<String, RuleCfg>,
    pub rtm: RtmCfg,
    #[serde(default)]
    pub ac_ref_shorthand: bool,
    pub suppression: Suppression,
}

#[derive(Debug, Deserialize)]
pub struct FileRule {
    pub glob: String,
    pub kind: String,
    #[serde(default)]
    pub frontmatter_required: Vec<String>,
    pub id_pattern: Option<String>,
    #[serde(default)]
    pub sections_required: Vec<String>,
    #[serde(default)]
    pub must_contain: Vec<String>,
    pub task_heading: Option<String>,
    #[serde(default)]
    pub task_fields_required: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct RuleCfg {
    pub level: String,
    #[serde(default)]
    pub applies_when_refs_match: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RtmCfg {
    pub mode: String,
    pub must_map: MustMap,
    pub srs_columns: SrsColumns,
}
#[derive(Debug, Deserialize)]
pub struct MustMap {
    pub priority: Vec<String>,
    pub release: Vec<String>,
}
#[derive(Debug, Deserialize)]
pub struct SrsColumns {
    pub id: usize,
    pub priority: usize,
    pub release: usize,
}
#[derive(Debug, Deserialize)]
pub struct Suppression {
    pub inline: String,
}

impl Rules {
    /// Rules shipped inside the binary (copy of the contract).
    pub fn embedded() -> Result<Self, String> {
        serde_norway::from_str(EMBEDDED).map_err(|e| e.to_string())
    }
    /// Rules from a file.
    pub fn from_file(p: &Path) -> Result<Self, String> {
        let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        serde_norway::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
    }
    /// Level for a code; `rtm` rules count as warnings here (the rtm command decides), unknown codes are errors.
    #[must_use]
    pub fn level(&self, code: &str) -> Level {
        match self.rules.get(code).map(|r| r.level.as_str()) {
            Some("warn" | "rtm") => Level::Warn,
            _ => Level::Error,
        }
    }
    /// Allowed statuses for a kind.
    #[must_use]
    pub fn statuses_for(&self, kind: &str) -> Vec<String> {
        self.statuses
            .get(kind)
            .and_then(|v| v.as_sequence())
            .map(|s| {
                s.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }
    /// Statuses at or after which a spec is locked.
    #[must_use]
    pub fn locked_statuses(&self) -> Vec<String> {
        let all = self.statuses_for("spec");
        let from = self
            .statuses
            .get("locked_from")
            .and_then(|v| v.as_str())
            .unwrap_or("Approved");
        let skip = all.iter().position(|s| s == from).unwrap_or(0);
        all.into_iter()
            .skip(skip)
            .filter(|s| s != "Superseded")
            .collect()
    }
    /// `(file-rule)` matching a repository-relative path.
    #[must_use]
    pub fn file_rule_for(&self, rel: &str) -> Option<&FileRule> {
        self.files
            .iter()
            .find(|f| crate::util::glob_match(&f.glob, rel))
    }
    #[must_use]
    pub fn proposed_marker(&self) -> String {
        self.id_sources
            .get("proposed_marker")
            .and_then(|v| v.as_str())
            .unwrap_or("(đề xuất)")
            .to_string()
    }
}
