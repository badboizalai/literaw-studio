//! `locked`: Approved+ specs may only change together with a CHG proposal (REQ-F00-09).
use std::path::Path;
use std::process::Command;

use crate::Diagnostic;
use crate::fm::{self, Parsed};
use crate::rules::Rules;
use crate::util::glob_match;

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
    }
}

#[must_use]
pub fn locked(root: &Path, base: &str) -> Vec<Diagnostic> {
    let Ok(rules) = Rules::embedded() else {
        return Vec::new();
    };
    let range = format!("{base}...HEAD");
    let changed = match git(root, &["diff", "--name-only", &range]) {
        Ok(s) => s,
        Err(e) => {
            return vec![Diagnostic::new(
                &rules,
                "GIT_ERROR",
                root,
                1,
                format!("git diff {range}: {e}"),
            )];
        }
    };
    let changed: Vec<&str> = changed.lines().collect();
    let lock = rules.locked_statuses();
    // CHG proposals present in this change -> spec ids they reference.
    let mut chg_specs = Vec::new();
    for c in changed
        .iter()
        .filter(|c| glob_match("specs/changes/CHG-*/proposal.md", c))
    {
        if let Ok(t) = std::fs::read_to_string(root.join(c))
            && let Parsed::Ok(f) = fm::parse(&t)
            && let Some(s) = f.str("spec")
        {
            chg_specs.push(s);
        }
    }
    let mut out = Vec::new();
    for c in changed
        .iter()
        .filter(|c| glob_match("specs/features/*/spec.md", c))
    {
        let Ok(old) = git(root, &["show", &format!("{base}:{c}")]) else {
            continue;
        }; // new spec
        let Parsed::Ok(f) = fm::parse(&old) else {
            continue;
        };
        let (Some(status), Some(id)) = (f.str("status"), f.str("id")) else {
            continue;
        };
        if lock.contains(&status) && !chg_specs.contains(&id) {
            out.push(Diagnostic::new(&rules, "SPEC_LOCKED", *c, 1, format!("{id} has status {status} at base; changes need specs/changes/CHG-nnnn-*/proposal.md with spec: {id}")));
        }
    }
    out
}
