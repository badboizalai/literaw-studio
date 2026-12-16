//! `check`: front-matter, template sections, IDs, links, EARS, REQ<->AC<->TC, open questions, tasks.
use regex::Regex;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::fm::{self, FrontMatter, Parsed};
use crate::ids::Index;
use crate::rules::{FileRule, Rules};
use crate::util::{rel, strip_code, walk};
use crate::{Diagnostic, Level};

fn rx(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
}

/// Ordered list of files (relative path, text) under the given paths.
fn load(root: &Path, paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut v = Vec::new();
    for p in paths {
        let p = if p.is_absolute() || p.exists() {
            p.clone()
        } else {
            root.join(p)
        };
        for f in walk(&p) {
            if f.extension().is_some_and(|e| e == "md")
                && !f.to_string_lossy().contains("_templates")
                && let Ok(t) = std::fs::read_to_string(&f)
            {
                v.push((f, t));
            }
        }
    }
    v
}

/// Check every Markdown file under `paths` (relative to `root` if not found as given).
#[must_use]
pub fn check(root: &Path, rules: &Rules, paths: &[PathBuf]) -> Vec<Diagnostic> {
    let files = load(root, paths);
    let extra: Vec<(String, String)> = files
        .iter()
        .map(|(p, t)| (rel(root, p), t.clone()))
        .collect();
    let index = Index::build(root, rules, &extra);
    let mut out = Vec::new();
    let mut seen_ids: std::collections::BTreeMap<String, (PathBuf, usize)> =
        std::collections::BTreeMap::new();
    for (p, t) in &files {
        out.extend(check_one(root, rules, &index, p, t, &mut seen_ids));
    }
    out
}

/// Check a single in-memory document (used by tests and editors). `path` decides the kind.
#[must_use]
pub fn check_text(root: &Path, rules: &Rules, path: &str, text: &str) -> Vec<Diagnostic> {
    let extra = vec![(path.to_string(), text.to_string())];
    let index = Index::build(root, rules, &extra);
    let mut seen = std::collections::BTreeMap::new();
    check_one(root, rules, &index, Path::new(path), text, &mut seen)
}

fn kind_of<'a>(
    rules: &'a Rules,
    root: &Path,
    path: &Path,
) -> (Option<String>, Option<&'a FileRule>) {
    let r = rel(root, path);
    if let Some(fr) = rules.file_rule_for(&r) {
        return (Some(fr.kind.clone()), Some(fr));
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let kind = match stem.as_str() {
        "spec" => Some("spec"),
        "plan" => Some("plan"),
        "tasks" => Some("tasks"),
        "verification" => Some("verification"),
        "proposal" if r.contains("CHG-") => Some("change"),
        _ => None,
    };
    let rule = kind.and_then(|k| rules.files.iter().find(|f| f.kind == k));
    (kind.map(str::to_string), rule)
}

fn check_one(
    root: &Path,
    rules: &Rules,
    index: &Index,
    path: &Path,
    text: &str,
    seen_ids: &mut std::collections::BTreeMap<String, (PathBuf, usize)>,
) -> Vec<Diagnostic> {
    let mut d: Vec<Diagnostic> = Vec::new();
    let file = path.to_path_buf();
    let lines: Vec<&str> = text.lines().collect();
    let parsed = fm::parse(text);
    let fmv: Option<&FrontMatter> = if let Parsed::Ok(f) = &parsed {
        Some(f)
    } else {
        None
    };
    let (kind, rule) = kind_of(rules, root, path);

    if let (Some(kind), Some(rule)) = (&kind, rule) {
        match &parsed {
            Parsed::Missing => d.push(Diagnostic::new(
                rules,
                "FRONTMATTER_MISSING",
                &file,
                1,
                "front-matter block (---) not found",
            )),
            Parsed::Invalid => d.push(Diagnostic::new(
                rules,
                "FRONTMATTER_MISSING",
                &file,
                1,
                "front-matter unparsable YAML",
            )),
            Parsed::Ok(f) => check_frontmatter(rules, &mut d, &file, kind, rule, f),
        }
        let body_start = fmv.map_or(0, |f| f.end_line);
        // Template sections.
        for sec in &rule.sections_required {
            if !lines
                .iter()
                .skip(body_start)
                .any(|l| l.starts_with(sec.as_str()))
            {
                d.push(Diagnostic::new(
                    rules,
                    "TEMPLATE_SECTION_MISSING",
                    &file,
                    1,
                    format!("missing section '{sec}'"),
                ));
            }
        }
        for m in &rule.must_contain {
            if !text.contains(m.as_str()) {
                d.push(Diagnostic::new(
                    rules,
                    "TEMPLATE_SECTION_MISSING",
                    &file,
                    1,
                    format!("missing required text '{m}'"),
                ));
            }
        }
        match kind.as_str() {
            "spec" => {
                check_spec_body(rules, &mut d, &file, &lines, fmv, seen_ids);
            }
            "tasks" => crate::tasks::check(rules, rule, &mut d, &file, &lines, index, seen_ids),
            _ => {}
        }
    }
    check_ids_and_links(rules, index, &mut d, &file, text);
    apply_suppressions(rules, &mut d, &lines);
    d
}

fn check_frontmatter(
    rules: &Rules,
    d: &mut Vec<Diagnostic>,
    file: &Path,
    kind: &str,
    rule: &FileRule,
    f: &FrontMatter,
) {
    for k in &rule.frontmatter_required {
        if f.get(k).is_none() {
            d.push(Diagnostic::new(
                rules,
                "FRONTMATTER_FIELD",
                file,
                1,
                format!("required field '{k}' missing"),
            ));
        }
    }
    if let Some(st) = f.str("status") {
        let allowed = rules.statuses_for(kind);
        if !allowed.is_empty() && !allowed.contains(&st) {
            d.push(Diagnostic::new(
                rules,
                "FRONTMATTER_STATUS",
                file,
                f.line_of("status"),
                format!("status '{st}' not in {allowed:?}"),
            ));
        }
    }
    if let (Some(pat), Some(id)) = (&rule.id_pattern, f.str("id")) {
        if !rx(pat).is_match(&id) {
            d.push(Diagnostic::new(
                rules,
                "ID_PATTERN",
                file,
                f.line_of("id"),
                format!("id '{id}' does not match {pat}"),
            ));
        } else if let Some(folder) = file
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            && folder.starts_with("SPEC-")
            && !folder.starts_with(&id)
        {
            d.push(Diagnostic::new(
                rules,
                "ID_PATTERN",
                file,
                f.line_of("id"),
                format!("folder '{folder}' does not start with id '{id}'"),
            ));
        }
    }
}

/// Lines of the section starting with `heading_prefix` as `(line_no_1based, text)` until the next `## `.
fn section<'a>(lines: &[&'a str], heading_prefix: &str) -> Vec<(usize, &'a str)> {
    let mut out = Vec::new();
    let mut inside = false;
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("## ") {
            inside = l.starts_with(heading_prefix);
            continue;
        }
        if inside {
            out.push((i + 1, *l));
        }
    }
    out
}

fn has_word(s: &str, w: &str) -> bool {
    rx(&format!(r"\b{w}\b")).is_match(s)
}

fn check_spec_body(
    rules: &Rules,
    d: &mut Vec<Diagnostic>,
    file: &Path,
    lines: &[&str],
    f: Option<&FrontMatter>,
    seen: &mut std::collections::BTreeMap<String, (PathBuf, usize)>,
) {
    let req_row = rx(r"^\|\s*(REQ-[A-Z]\d{2}-\d{2})\s*\|\s*([A-Za-z]+)\s*\|(.*)$");
    let mut reqs: Vec<(String, usize)> = Vec::new();
    for (ln, l) in section(lines, "## 3.") {
        if let Some(c) = req_row.captures(l) {
            let id = c[1].to_string();
            let text = c[3].to_string();
            dup(rules, d, seen, file, &id, ln);
            let kind = c[2].to_lowercase();
            let shall = has_word(&text, "SHALL");
            let trig = match kind.as_str() {
                "event" => has_word(&text, "WHEN"),
                "state" => has_word(&text, "WHILE"),
                "unwanted" => has_word(&text, "IF") && has_word(&text, "THEN"),
                "optional" => has_word(&text, "WHERE"),
                _ => true,
            };
            if !shall || !trig {
                d.push(Diagnostic::new(
                    rules,
                    "EARS_KEYWORD",
                    file,
                    ln,
                    format!(
                        "{id}: text lacks SHALL / trigger keyword for type '{}'",
                        &c[2]
                    ),
                ));
            }
            reqs.push((id, ln));
        }
    }
    // ACs.
    let ac_head = rx(r"^- \*\*(AC-[A-Z]\d{2}-\d{2})\*\*\s*(?:\(([^)]*)\))?");
    let req_full = rx(r"REQ-[A-Z]\d{2}-\d{2}");
    let tc = rx(r"TC-(?:UNIT|INT|E2E|PERF|GOLD)-[A-Z0-9]+-\d{3}");
    let sec = section(lines, "## 4.");
    let mut referenced: BTreeSet<String> = BTreeSet::new();
    let mut any_gold_perf = false;
    let mut i = 0;
    while i < sec.len() {
        let (ln, l) = sec[i];
        if let Some(c) = ac_head.captures(l) {
            let id = c[1].to_string();
            dup(rules, d, seen, file, &id, ln);
            let mut j = i + 1;
            while j < sec.len() && !sec[j].1.starts_with("- **AC-") {
                j += 1;
            }
            let block: Vec<&str> = sec[i + 1..j].iter().map(|x| x.1).collect();
            let has_tc = block
                .iter()
                .any(|b| b.contains("Kiểm chứng") && tc.is_match(b));
            if !has_tc {
                d.push(Diagnostic::new(
                    rules,
                    "AC_NO_TC",
                    file,
                    ln,
                    format!("{id}: missing 'Kiểm chứng:' line with a TC id"),
                ));
            }
            if block
                .iter()
                .any(|b| b.contains("TC-GOLD") || b.contains("TC-PERF"))
            {
                any_gold_perf = true;
            }
            if let Some(h) = c.get(2) {
                let mut prefix = String::new();
                for tok in h.as_str().split([',', ';']) {
                    let tok = tok.trim();
                    if let Some(m) = req_full.find(tok) {
                        referenced.insert(m.as_str().to_string());
                        prefix = m.as_str()[..m.as_str().len() - 2].to_string();
                    } else if rules.ac_ref_shorthand
                        && rx(r"^-?\d{2}$").is_match(tok)
                        && !prefix.is_empty()
                    {
                        referenced.insert(format!("{prefix}{}", tok.trim_start_matches('-')));
                    }
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    for (id, ln) in &reqs {
        if !referenced.contains(id) {
            d.push(Diagnostic::new(
                rules,
                "REQ_NO_AC",
                file,
                *ln,
                format!("{id} is not referenced by any AC"),
            ));
        }
    }
    // Image-output ACs should reference GOLD/PERF.
    if let (Some(f), Some(cfg)) = (f, rules.rules.get("AC_IMAGE_NEEDS_GOLD_PERF"))
        && let (Some(pat), Some(id)) = (&cfg.applies_when_refs_match, f.str("id"))
        && rx(pat).is_match(&id)
        && !any_gold_perf
        && !sec.is_empty()
    {
        d.push(Diagnostic::new(
            rules,
            "AC_IMAGE_NEEDS_GOLD_PERF",
            file,
            1,
            "no AC references TC-GOLD or TC-PERF",
        ));
    }
    // Open questions.
    let status = f.and_then(|f| f.str("status")).unwrap_or_default();
    let locked = rules.locked_statuses().contains(&status);
    for (ln, l) in section(lines, "## 9.") {
        if l.trim_start().starts_with("- [ ]") {
            if locked {
                d.push(Diagnostic::new(
                    rules,
                    "OPEN_QUESTIONS_NOT_EMPTY",
                    file,
                    ln,
                    format!("unchecked open question while status={status}"),
                ));
            } else if status == "Review" {
                let parts: Vec<&str> = l.split(" — ").map(str::trim).collect();
                if parts.len() < 4
                    || parts[parts.len() - 1].is_empty()
                    || parts[parts.len() - 2].is_empty()
                {
                    d.push(Diagnostic::new(
                        rules,
                        "OPEN_QUESTION_NO_OWNER",
                        file,
                        ln,
                        "open question needs '— owner — deadline'",
                    ));
                }
            }
        }
    }
}

fn dup(
    rules: &Rules,
    d: &mut Vec<Diagnostic>,
    seen: &mut std::collections::BTreeMap<String, (PathBuf, usize)>,
    file: &Path,
    id: &str,
    ln: usize,
) {
    if let Some((f0, l0)) = seen.get(id) {
        d.push(Diagnostic::new(
            rules,
            "ID_DUPLICATE",
            file,
            ln,
            format!("{id} already defined at {}:{l0}", f0.display()),
        ));
    } else {
        seen.insert(id.to_string(), (file.to_path_buf(), ln));
    }
}

fn check_ids_and_links(
    rules: &Rules,
    index: &Index,
    d: &mut Vec<Diagnostic>,
    file: &Path,
    text: &str,
) {
    let marker = rules.proposed_marker();
    let stripped = strip_code(text);
    let link = rx(r"\[[^\]]*\]\(([^)\s]+)\)");
    let dir = file.parent().unwrap_or_else(|| Path::new("."));
    let mut in_fm = text.starts_with("---");
    for (i, l) in stripped.iter().enumerate() {
        let ln = i + 1;
        if in_fm && i > 0 && l.trim_end() == "---" {
            in_fm = false;
        }
        if !l.contains(&marker) {
            let depends = l.trim_start().starts_with("- **Depends:**");
            for (fam, id) in index.refs_in(l) {
                if depends && fam == "T" {
                    continue; // reported as TASK_DEP_UNKNOWN
                }
                if !index.known(&fam, &id) {
                    d.push(Diagnostic::new(
                        rules,
                        "ID_UNKNOWN",
                        file,
                        ln,
                        format!("{id} is not defined in any {fam} source"),
                    ));
                }
            }
        }
        for c in link.captures_iter(l) {
            let target = &c[1];
            if target.starts_with("http")
                || target.starts_with("mailto:")
                || target.starts_with('#')
            {
                continue;
            }
            let path_part = target.split('#').next().unwrap_or("");
            if path_part.is_empty() {
                continue;
            }
            if !dir.join(path_part).exists() {
                d.push(Diagnostic::new(
                    rules,
                    "LINK_BROKEN",
                    file,
                    ln,
                    format!("link target not found: {target}"),
                ));
            }
        }
    }
}

fn apply_suppressions(rules: &Rules, d: &mut Vec<Diagnostic>, lines: &[&str]) {
    let re = rx(&rules.suppression.inline);
    let mut sup: Vec<(usize, String, String)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if let Some(c) = re.captures(l) {
            sup.push((i + 1, c["rule"].to_string(), c["reason"].to_string()));
        }
    }
    if sup.is_empty() {
        return;
    }
    let file = d.first().map(|x| x.file.clone());
    d.retain(|x| {
        !sup.iter()
            .any(|(ln, r, _)| *r == x.code && (x.line == *ln || x.line == *ln + 1))
    });
    if let Some(file) = file {
        for (ln, r, reason) in sup {
            d.push(Diagnostic {
                code: "SUPPRESSED".into(),
                level: Level::Warn,
                file: file.clone(),
                line: ln,
                message: format!("{r} suppressed: {reason}"),
            });
        }
    }
}
