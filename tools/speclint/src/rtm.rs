//! `rtm`: FR -> SPEC -> TC traceability check and generation (REQ-F00-10/11, DEC-009).
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::fm::{self, Parsed};
use crate::rules::Rules;
use crate::util::{glob_match, rel, walk};
use crate::{Diagnostic, Level};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtmMode {
    Warn,
    Enforce,
}

pub struct RtmReport {
    pub diagnostics: Vec<Diagnostic>,
    pub markdown: String,
    pub mode: RtmMode,
}

impl RtmReport {
    /// 0 unless mode is `Enforce` and diagnostics exist.
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        i32::from(self.mode == RtmMode::Enforce && !self.diagnostics.is_empty())
    }
}

fn rx(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
}

#[must_use]
pub fn rtm(root: &Path, rules: &Rules, mode: Option<RtmMode>) -> RtmReport {
    let mode = mode.unwrap_or(if rules.rtm.mode == "enforce" {
        RtmMode::Enforce
    } else {
        RtmMode::Warn
    });
    let level = if mode == RtmMode::Enforce {
        Level::Error
    } else {
        Level::Warn
    };
    let mut diags = Vec::new();
    let tc = rx(r"TC-(?:UNIT|INT|E2E|PERF|GOLD)-[A-Z0-9]+-\d{3}");

    // SRS table.
    let srs_rel = rules
        .id_sources
        .get("FR")
        .and_then(|v| v.get("file"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let srs_path = root.join(srs_rel);
    let mut frs: Vec<(String, String, bool)> = Vec::new(); // id, name, must_map
    if let Ok(t) = std::fs::read_to_string(&srs_path) {
        let c = &rules.rtm.srs_columns;
        for l in t.lines() {
            if !l.starts_with("| FR-") {
                continue;
            }
            let cells: Vec<&str> = l
                .trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            let get = |n: usize| cells.get(n - 1).copied().unwrap_or("");
            let must = rules
                .rtm
                .must_map
                .priority
                .iter()
                .any(|p| p == get(c.priority))
                && rules
                    .rtm
                    .must_map
                    .release
                    .iter()
                    .any(|r| r == get(c.release));
            frs.push((get(c.id).to_string(), get(2).to_string(), must));
        }
    }

    // Specs.
    let mut fr_specs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut spec_tcs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut verified: Vec<(String, std::path::PathBuf)> = Vec::new();
    let files = walk(root);
    for f in &files {
        let r = rel(root, f);
        if !glob_match("specs/features/*/spec.md", &r) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Parsed::Ok(fmv) = fm::parse(&text) else {
            continue;
        };
        let Some(id) = fmv.str("id") else { continue };
        if let Some(seq) = fmv
            .get("refs")
            .and_then(|v| v.get("fr"))
            .and_then(|v| v.as_sequence())
        {
            for fr in seq.iter().filter_map(|x| x.as_str()) {
                fr_specs
                    .entry(fr.to_string())
                    .or_default()
                    .insert(id.clone());
            }
        }
        spec_tcs
            .entry(id.clone())
            .or_default()
            .extend(tc.find_iter(&text).map(|m| m.as_str().to_string()));
        if matches!(fmv.str("status").as_deref(), Some("Verified" | "Done")) {
            verified.push((id, f.with_file_name("verification.md")));
        }
    }
    for (id, name, must) in &frs {
        if *must && !fr_specs.contains_key(id) {
            let mut dg = Diagnostic::new(
                rules,
                "RTM_FR_UNMAPPED",
                &srs_path,
                1,
                format!("{id} ({name}) priority M / MVP is not referenced by any spec refs.fr"),
            );
            dg.level = level;
            diags.push(dg);
        }
    }

    // TC tags in code.
    let mut implemented: BTreeSet<String> = BTreeSet::new();
    if let Some(src) = rules
        .id_sources
        .get("TC")
        .and_then(|v| v.get("implemented"))
    {
        let globs: Vec<String> = src
            .get("globs")
            .and_then(|v| v.as_sequence())
            .map(|s| {
                s.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        for f in &files {
            let r = rel(root, f);
            if globs.iter().any(|g| glob_match(g, &r))
                && let Ok(t) = std::fs::read_to_string(f)
            {
                implemented.extend(tc.find_iter(&t).map(|m| m.as_str().to_string()));
            }
        }
    }
    for (spec, vpath) in &verified {
        let Ok(t) = std::fs::read_to_string(vpath) else {
            continue;
        };
        for (i, l) in t.lines().enumerate() {
            for m in tc.find_iter(l) {
                if !implemented.contains(m.as_str()) {
                    let mut dg = Diagnostic::new(
                        rules,
                        "RTM_TC_MISSING",
                        vpath,
                        i + 1,
                        format!("{} listed for {spec} has no tag in code", m.as_str()),
                    );
                    dg.level = level;
                    diags.push(dg);
                }
            }
        }
    }

    // Generated table.
    let mut md = String::from(
        "<!-- @generated by `speclint rtm` — do not edit by hand -->\n# RTM (generated)\n\n| FR | Tên | SPEC | TC |\n|---|---|---|---|\n",
    );
    for (id, name, _) in &frs {
        let specs: Vec<String> = fr_specs
            .get(id)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        let tcs: BTreeSet<String> = specs
            .iter()
            .flat_map(|s| spec_tcs.get(s).cloned().unwrap_or_default())
            .collect();
        let sp = if specs.is_empty() {
            "—".to_string()
        } else {
            specs.join(", ")
        };
        let tc_s = if tcs.is_empty() {
            "—".to_string()
        } else {
            tcs.into_iter().collect::<Vec<_>>().join(", ")
        };
        let _ = writeln!(md, "| {id} | {name} | {sp} | {tc_s} |");
    }
    RtmReport {
        diagnostics: diags,
        markdown: md,
        mode,
    }
}
