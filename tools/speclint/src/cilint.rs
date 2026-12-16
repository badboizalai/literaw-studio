//! `ci-lint`: workflows must take the toolchain from `rust-toolchain.toml` (REQ-F00-02).
use regex::Regex;
use std::path::Path;

use crate::Diagnostic;
use crate::rules::Rules;
use crate::util::walk;

/// Lint workflow files under `dir`; `root` holds `rust-toolchain.toml`.
#[must_use]
pub fn ci_lint(root: &Path, dir: &Path) -> Vec<Diagnostic> {
    let Ok(level_rules) = Rules::embedded() else {
        return Vec::new();
    };
    let channel = std::fs::read_to_string(root.join("rust-toolchain.toml"))
        .ok()
        .and_then(|t| {
            Regex::new(r#"channel\s*=\s*"([^"]+)""#)
                .ok()
                .and_then(|r| r.captures(&t).map(|c| c[1].to_string()))
        })
        .unwrap_or_default();
    let stable = Regex::new(r"dtolnay/rust-toolchain@(stable|beta|nightly)").ok();
    let explicit = Regex::new(r"^\s*toolchain:\s*['\x22]?([^'\x22\s#]+)").ok();
    let mut out = Vec::new();
    for f in walk(dir) {
        if !f.extension().is_some_and(|e| e == "yml" || e == "yaml") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        for (i, l) in text.lines().enumerate() {
            if l.trim_start().starts_with('#') {
                continue;
            }
            if stable.as_ref().is_some_and(|r| r.is_match(l)) {
                out.push(Diagnostic::new(
                    &level_rules,
                    "CI_TOOLCHAIN_UNPINNED",
                    &f,
                    i + 1,
                    "unpinned toolchain action; use rust-toolchain.toml",
                ));
            } else if let Some(c) = explicit.as_ref().and_then(|r| r.captures(l))
                && c[1] != channel
            {
                out.push(Diagnostic::new(
                    &level_rules,
                    "CI_TOOLCHAIN_UNPINNED",
                    &f,
                    i + 1,
                    format!(
                        "toolchain '{}' differs from rust-toolchain.toml '{channel}'",
                        &c[1]
                    ),
                ));
            }
        }
    }
    out
}
