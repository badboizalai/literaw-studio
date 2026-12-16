//! `tasks.md` rules: required fields, dependency validity, cycles, routing.
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::Diagnostic;
use crate::ids::Index;
use crate::rules::{FileRule, Rules};

type RawTask<'a> = (String, usize, Vec<(usize, &'a str)>);

fn rx(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
}

pub fn check(
    rules: &Rules,
    rule: &FileRule,
    d: &mut Vec<Diagnostic>,
    file: &Path,
    lines: &[&str],
    index: &Index,
    seen: &mut BTreeMap<String, (PathBuf, usize)>,
) {
    let Some(head_pat) = &rule.task_heading else {
        return;
    };
    let head = rx(head_pat);
    let id_re = rx(r"T-[A-Z]\d{2}-\d{2}");
    // (id, start line, block lines)
    let mut tasks: Vec<RawTask> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if let Some(c) = head.captures(l) {
            tasks.push((c[1].to_string(), i + 1, Vec::new()));
        } else if l.starts_with("## ") {
            tasks.push((String::new(), i + 1, Vec::new()));
        } else if let Some(t) = tasks.last_mut() {
            t.2.push((i + 1, *l));
        }
    }
    let ids: BTreeSet<String> = tasks
        .iter()
        .filter(|t| !t.0.is_empty())
        .map(|t| t.0.clone())
        .collect();
    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, ln, block) in &tasks {
        if id.is_empty() {
            continue;
        }
        if let Some((f0, l0)) = seen.get(id) {
            d.push(Diagnostic::new(
                rules,
                "ID_DUPLICATE",
                file,
                *ln,
                format!("{id} already defined at {}:{l0}", f0.display()),
            ));
        } else {
            seen.insert(id.clone(), (file.to_path_buf(), *ln));
        }
        for field in &rule.task_fields_required {
            if !block
                .iter()
                .any(|(_, l)| l.trim_start().starts_with(&format!("- {field}")))
            {
                d.push(Diagnostic::new(
                    rules,
                    "TASK_FIELD_MISSING",
                    file,
                    *ln,
                    format!("{id}: missing field {field}"),
                ));
            }
        }
        let mut deps = Vec::new();
        if let Some((dl, l)) = block
            .iter()
            .find(|(_, l)| l.trim_start().starts_with("- **Depends:**"))
        {
            for m in id_re.find_iter(l) {
                let dep = m.as_str().to_string();
                if !ids.contains(&dep) && !index.known("T", &dep) {
                    d.push(Diagnostic::new(
                        rules,
                        "TASK_DEP_UNKNOWN",
                        file,
                        *dl,
                        format!("{id} depends on unknown {dep}"),
                    ));
                }
                deps.push(dep);
            }
        }
        graph.insert(id.clone(), deps);
        if let Some((rl, l)) = block
            .iter()
            .find(|(_, l)| l.trim_start().starts_with("- **Routing:**"))
        {
            let model_ok = rx(r"model=(opus|sonnet|haiku|human)\b").is_match(l);
            let effort_ok = rx(r"effort=([a-z]+)")
                .captures(l)
                .is_none_or(|c| matches!(&c[1], "low" | "medium" | "high" | "xhigh"));
            if !model_ok || !effort_ok {
                d.push(Diagnostic::new(
                    rules,
                    "TASK_ROUTING_INVALID",
                    file,
                    *rl,
                    format!("{id}: invalid routing '{}'", l.trim()),
                ));
            }
        }
    }
    // Cycle detection.
    let mut state: BTreeMap<&str, u8> = BTreeMap::new();
    for n in graph.keys() {
        if !state.contains_key(n.as_str())
            && let Some(c) = dfs(n, &graph, &mut state, &mut Vec::new())
        {
            let ln = tasks.iter().find(|t| &t.0 == n).map_or(1, |t| t.1);
            d.push(Diagnostic::new(
                rules,
                "TASK_DEP_CYCLE",
                file,
                ln,
                format!("dependency cycle: {}", c.join(" -> ")),
            ));
            break;
        }
    }
}

fn dfs<'a>(
    n: &'a str,
    g: &'a BTreeMap<String, Vec<String>>,
    st: &mut BTreeMap<&'a str, u8>,
    path: &mut Vec<&'a str>,
) -> Option<Vec<String>> {
    st.insert(n, 1);
    path.push(n);
    for m in g.get(n).into_iter().flatten() {
        if !g.contains_key(m.as_str()) {
            continue;
        }
        match st.get(m.as_str()) {
            Some(1) => {
                let mut c: Vec<String> = path.iter().map(ToString::to_string).collect();
                c.push(m.clone());
                return Some(c);
            }
            None => {
                if let Some(c) = dfs(m, g, st, path) {
                    return Some(c);
                }
            }
            _ => {}
        }
    }
    path.pop();
    st.insert(n, 2);
    None
}
