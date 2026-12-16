//! ID index: where each ID family is defined, and ID scanning in text.
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::rules::Rules;
use crate::util::{glob_match, rel, walk};

/// Text patterns used to find *references* to IDs per family.
pub const REF_PATTERNS: &[(&str, &str)] = &[
    ("FR", r"\bFR-\d{3}\b"),
    ("NFR", r"\bNFR-\d{3}\b"),
    ("US", r"\bUS-\d{3}\b"),
    ("ADR", r"\bADR-\d{3}\b"),
    ("RISK", r"\bRISK-\d{3}\b"),
    ("BLK", r"\bBLK-(?:\d{3}|ARCH-\d{2})\b"),
    ("IMP", r"\bIMP-[A-Z]+-\d{3}\b"),
    ("REQ", r"\bREQ-[A-Z]\d{2}-\d{2}\b"),
    ("AC", r"\bAC-[A-Z]\d{2}-\d{2}\b"),
    ("T", r"\bT-[A-Z]\d{2}-\d{2}\b"),
];
/// Families whose definitions are also harvested from the files being checked.
const SELF_DEFINED: &[&str] = &["REQ", "AC", "T"];

pub struct Index {
    pub defs: BTreeMap<String, BTreeSet<String>>,
    pub available: BTreeSet<String>,
    refs: Vec<(String, Regex)>,
}

fn re(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
}

impl Index {
    /// Build from repository `root`, plus extra files (the ones being checked) for self-defined families.
    #[must_use]
    pub fn build(root: &Path, rules: &Rules, extra: &[(String, String)]) -> Self {
        let files = walk(root);
        let rels: Vec<(String, &std::path::PathBuf)> =
            files.iter().map(|p| (rel(root, p), p)).collect();
        let mut defs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut available = BTreeSet::new();
        for (fam, _) in REF_PATTERNS {
            let Some(src) = rules.id_sources.get(*fam) else {
                continue;
            };
            let pattern = src.get("pattern").and_then(|v| v.as_str()).map(re);
            let from_name = src
                .get("pattern_from_filename")
                .and_then(|v| v.as_str())
                .map(re);
            let mut matched_files: Vec<&std::path::PathBuf> = Vec::new();
            if let Some(f) = src.get("file").and_then(|v| v.as_str()) {
                matched_files.extend(rels.iter().filter(|(r, _)| r == f).map(|(_, p)| *p));
            }
            if let Some(g) = src.get("glob").and_then(|v| v.as_str()) {
                matched_files.extend(
                    rels.iter()
                        .filter(|(r, _)| glob_match(g, r))
                        .map(|(_, p)| *p),
                );
            }
            if matched_files.is_empty() {
                continue;
            }
            available.insert((*fam).to_string());
            let set = defs.entry((*fam).to_string()).or_default();
            for p in matched_files {
                if let Some(fr) = &from_name {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if let Some(c) = fr.captures(&name) {
                        set.insert(c[1].to_string());
                    }
                }
                if let (Some(pat), Ok(text)) = (&pattern, std::fs::read_to_string(p)) {
                    for line in text.lines() {
                        for c in pat.captures_iter(line) {
                            set.insert(c[1].to_string());
                        }
                    }
                }
            }
        }
        // Self-defined families are always "available" when we are checking spec files.
        for fam in SELF_DEFINED {
            let Some(src) = rules.id_sources.get(*fam) else {
                continue;
            };
            let Some(pat) = src.get("pattern").and_then(|v| v.as_str()).map(re) else {
                continue;
            };
            available.insert((*fam).to_string());
            let set = defs.entry((*fam).to_string()).or_default();
            for (_, text) in extra {
                for line in text.lines() {
                    for c in pat.captures_iter(line) {
                        set.insert(c[1].to_string());
                    }
                }
            }
        }
        let refs = REF_PATTERNS
            .iter()
            .map(|(f, p)| ((*f).to_string(), re(p)))
            .collect();
        Self {
            defs,
            available,
            refs,
        }
    }

    /// All `(family, id, byte_offset)` references in a (code-stripped) line.
    #[must_use]
    pub fn refs_in(&self, line: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (fam, r) in &self.refs {
            for m in r.find_iter(line) {
                out.push((fam.clone(), m.as_str().to_string()));
            }
        }
        out
    }

    #[must_use]
    pub fn known(&self, fam: &str, id: &str) -> bool {
        !self.available.contains(fam) || self.defs.get(fam).is_some_and(|s| s.contains(id))
    }
}
