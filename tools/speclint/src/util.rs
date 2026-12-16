//! Small shared helpers: globbing, directory walking, markdown stripping.
use regex::Regex;
use std::path::{Path, PathBuf};

/// Convert a glob (`**`, `*`, `?`) to an anchored regex.
#[must_use]
pub fn glob_regex(glob: &str) -> Regex {
    let mut re = String::from("^");
    let chars: Vec<char> = glob.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' if chars.get(i + 1) == Some(&'*') => {
                if chars.get(i + 2) == Some(&'/') {
                    re.push_str("(?:.*/)?");
                    i += 3;
                } else {
                    re.push_str(".*");
                    i += 2;
                }
                continue;
            }
            '*' => re.push_str("[^/]*"),
            '?' => re.push_str("[^/]"),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    re.push('$');
    Regex::new(&re).unwrap_or_else(|_| Regex::new("^$").unwrap_or_else(|_| unreachable!()))
}

#[must_use]
pub fn glob_match(glob: &str, rel: &str) -> bool {
    glob_regex(glob).is_match(rel)
}

/// All files below `dir` (or `dir` itself if a file), skipping VCS/build dirs.
#[must_use]
pub fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if dir.is_file() {
        out.push(dir.to_path_buf());
        return out;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        let p = e.path();
        if p.is_dir() {
            if matches!(name.as_str(), ".git" | "target" | "node_modules" | "dist") {
                continue;
            }
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// Repository-relative path with forward slashes (falls back to the full path).
#[must_use]
pub fn rel(root: &Path, p: &Path) -> String {
    let r = p.strip_prefix(root).unwrap_or(p);
    r.to_string_lossy().replace('\\', "/")
}

/// Mask fenced code blocks and inline code so IDs/links inside them are ignored. Line count is preserved.
#[must_use]
pub fn strip_code(text: &str) -> Vec<String> {
    let inline = Regex::new(r"`[^`\n]*`").unwrap_or_else(|_| unreachable!());
    let mut in_fence = false;
    text.lines()
        .map(|l| {
            if l.trim_start().starts_with("```") {
                in_fence = !in_fence;
                return String::new();
            }
            if in_fence {
                return String::new();
            }
            inline.replace_all(l, "").to_string()
        })
        .collect()
}
