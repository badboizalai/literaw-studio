//! PII redaction per `specs/features/SPEC-F06-logging-crash-diagnostics/contracts/redaction-rules.md`.
//! Layer 1: [`PathField`] / [`Redacted`] at call sites. Layer 2: [`Redactor::redact_text`] regexes.
use std::fmt;
use std::path::Path;
use std::sync::OnceLock;

use regex::{Captures, Regex};

/// Stable per-install redactor (salted hash of each path component).
// shortcut: no Unicode normalisation, so NFC/NFD spellings of one name hash differently; add unicode-normalization if log correlation needs it.
#[derive(Debug, Clone)]
pub struct Redactor {
    salt: [u8; 16],
    username: Option<String>,
}

fn rx(cell: &'static OnceLock<Regex>, pat: &str) -> Option<&'static Regex> {
    // Patterns are constants verified by tests; on failure we skip that rule rather than panic.
    if cell.get().is_none() {
        let _ = cell.set(Regex::new(pat).ok()?);
    }
    cell.get()
}

impl Redactor {
    #[must_use]
    pub fn new(salt: [u8; 16], username: Option<String>) -> Self {
        Self {
            salt,
            username: username.filter(|u| !u.is_empty()),
        }
    }

    fn hash(&self, s: &str) -> String {
        let mut h = blake3::Hasher::new();
        h.update(&self.salt);
        h.update(s.as_bytes());
        let b = h.finalize();
        let b = b.as_bytes();
        format!("<h:{:02x}{:02x}{:02x}{:02x}>", b[0], b[1], b[2], b[3])
    }

    /// Hash a file name but keep a short ASCII extension (and `.literaw.json`).
    fn hash_file(&self, name: &str) -> String {
        if let Some(stem) = name.strip_suffix(".literaw.json") {
            return format!("{}.literaw.json", self.hash(stem));
        }
        match name.rsplit_once('.') {
            Some((stem, ext))
                if !stem.is_empty()
                    && (1..=8).contains(&ext.len())
                    && ext.bytes().all(|b| b.is_ascii_alphanumeric()) =>
            {
                format!("{}.{ext}", self.hash(stem))
            }
            _ => self.hash(name),
        }
    }

    /// Redact a filesystem path (Windows, UNC, POSIX; `\\?\` prefix dropped).
    #[must_use]
    pub fn redact_path(&self, path: &str) -> String {
        let p = path.strip_prefix(r"\\?\").unwrap_or(path);
        let (head, sep, rest): (String, char, &str) = if let Some(r) = p.strip_prefix(r"\\") {
            (r"\\".into(), '\\', r)
        } else if p.as_bytes().get(1) == Some(&b':') && p.len() >= 2 && p.is_char_boundary(2) {
            (
                format!("{}\\", &p[..2]),
                '\\',
                p[2..].trim_start_matches(['\\', '/']),
            )
        } else if let Some(r) = p.strip_prefix('/') {
            ("/".into(), '/', r)
        } else {
            (String::new(), if p.contains('\\') { '\\' } else { '/' }, p)
        };
        let mut comps: Vec<&str> = rest.split(['\\', '/']).filter(|c| !c.is_empty()).collect();
        let mut head = head;
        // `<drive>\Users\<name>` / `/home/<name>` / `/Users/<name>` collapse to `~`.
        if comps.len() >= 2
            && (comps[0].eq_ignore_ascii_case("users") || comps[0] == "home")
            && head != r"\\"
        {
            comps.drain(..2);
            head = format!("~{sep}");
        }
        let last = comps.len().saturating_sub(1);
        let body = comps
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if i == last {
                    self.hash_file(c)
                } else {
                    self.hash(c)
                }
            })
            .collect::<Vec<_>>()
            .join(&sep.to_string());
        head + &body
    }

    /// Layer 2: scrub free text (paths, emails, IPs, user name).
    #[must_use]
    pub fn redact_text(&self, text: &str) -> String {
        static EMAIL: OnceLock<Regex> = OnceLock::new();
        static PATH: OnceLock<Regex> = OnceLock::new();
        static IP: OnceLock<Regex> = OnceLock::new();
        let mut s = text.to_owned();
        if let Some(re) = rx(&EMAIL, r"[\w.+-]+@[\w-]+\.[\w.]+") {
            s = re.replace_all(&s, "<redacted:email>").into_owned();
        }
        if let Some(re) = rx(
            &PATH,
            r#"\\\\[^\s"']+|(?i:\b[a-z]:\\[^\s"']+)|/(?:home|Users|mnt)/[^\s"']+"#,
        ) {
            s = re
                .replace_all(&s, |c: &Captures| self.redact_path(&c[0]))
                .into_owned();
        }
        // shortcut: IPv6 only when it contains `::` or has 8 groups; `a::b` rust paths of hex-only idents may over-redact.
        if let Some(re) = rx(
            &IP,
            r"(?i)\b(?:\d{1,3}\.){3}\d{1,3}\b|\b(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}\b|\b(?:[0-9a-f]{1,4}:){1,7}:[0-9a-f]{0,4}(?::[0-9a-f]{1,4}){0,6}\b",
        ) {
            s = re.replace_all(&s, "<redacted:ip>").into_owned();
        }
        if let Some(u) = &self.username {
            s = s.replace(u.as_str(), "<redacted:user>");
        }
        s
    }
}

static GLOBAL: OnceLock<Redactor> = OnceLock::new();

/// Install the process-wide redactor used by [`PathField`]. Returns false if already set.
pub fn init_global(r: Redactor) -> bool {
    GLOBAL.set(r).is_ok()
}

/// `Display` a path redacted. Before [`init_global`] it uses an all-zero salt (still hides names).
pub struct PathField<'a>(pub &'a Path);

impl fmt::Display for PathField<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fallback;
        let r = if let Some(r) = GLOBAL.get() {
            r
        } else {
            fallback = Redactor::new([0; 16], None);
            &fallback
        };
        f.write_str(&r.redact_path(&self.0.to_string_lossy()))
    }
}

/// Value that never prints (`Display` and `Debug` both give `<redacted>`).
pub struct Redacted<T>(pub T);

impl<T> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}
impl<T> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}
