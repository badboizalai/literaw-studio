//! Export file names (REQ-P12-15, REQ-P12-16): `contracts/filename-template.md`.

use super::settings::Overwrite;
use super::validate::{Violation, check_template};
use icu_normalizer::ComposingNormalizerBorrowed;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Longest full path, in UTF-16 units (BR-018).
const MAX_PATH_UNITS: usize = 240;
/// Room kept for the conflict suffix `-9999`.
const SUFFIX_UNITS: usize = 5;
const MAX_SUFFIX: u32 = 9999;

#[derive(Clone, Debug)]
pub struct NameContext {
    pub original_stem: String,
    pub capture_time_ms: Option<i64>,
    pub mtime_ms: i64,
    pub seq: u32,
    pub camera: Option<String>,
    pub preset: Option<String>,
    pub rating: u8,
}

/// `String`s are file names with their extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    Use(String),
    Skip,
    Ask { candidate: String },
}

/// One per export job: remembers the names already given out.
pub struct NameGenerator {
    utc_offset_s: fn(i64) -> i32,
    taken: HashSet<(PathBuf, String)>,
    // Where the suffix search resumes: names are never released, so lower ones stay used.
    next_suffix: HashMap<(PathBuf, String), u32>,
    // Listed once per directory; the commit step re-checks the disk (contract §3).
    on_disk: HashMap<PathBuf, HashSet<String>>,
}

impl NameGenerator {
    /// `utc_offset_s(unix_ms)` is the machine's offset from UTC at that instant.
    #[must_use]
    pub fn new(utc_offset_s: fn(i64) -> i32) -> Self {
        Self {
            utc_offset_s,
            taken: HashSet::new(),
            next_suffix: HashMap::new(),
            on_disk: HashMap::new(),
        }
    }

    /// Sanitised name without extension, short enough for `dir/name-9999.ext`.
    ///
    /// # Errors
    /// `unknown_token`, `unbalanced` or `path_too_long`.
    pub fn render(
        &self,
        template: &str,
        ctx: &NameContext,
        dir: &Path,
        ext: &str,
    ) -> Result<String, Violation> {
        check_template(template).map_err(|r| violation("/filenameTemplate", r))?;
        let used = units(&dir.to_string_lossy()) + 1 + SUFFIX_UNITS + 1 + units(ext);
        let max = MAX_PATH_UNITS.saturating_sub(used);
        let mut original = nfc(&ctx.original_stem);
        loop {
            let (raw, has_original) = self.expand(template, ctx, &original);
            let name = sanitise(&raw);
            if units(&name) <= max {
                return Ok(name);
            }
            // Only the `{original}` part is cut, one whole character at a time.
            if !has_original || original.pop().is_none() {
                return Err(violation("/destination", "path_too_long"));
            }
        }
    }

    /// Final file name for `name.ext` in `dir` under `mode`.
    ///
    /// # Errors
    /// `unreadable` destination or `name_exhausted`.
    pub fn resolve(
        &mut self,
        dir: &Path,
        name: &str,
        ext: &str,
        mode: Overwrite,
    ) -> Result<Resolution, Violation> {
        let file = format!("{name}.{ext}");
        let (on_disk, in_job) = self.conflicts(dir, &file)?;
        match mode {
            _ if !on_disk && !in_job => Ok(self.reserve(dir, file)),
            Overwrite::Skip => Ok(Resolution::Skip),
            // Two images of one job are always renamed, so there is nothing to ask.
            Overwrite::Ask if !in_job => Ok(Resolution::Ask { candidate: file }),
            Overwrite::Ask | Overwrite::Rename => self.rename(dir, name, ext),
        }
    }

    /// The user chose "overwrite": replaces a file on disk, never another image of this job.
    ///
    /// # Errors
    /// Same as [`Self::resolve`].
    pub fn overwrite(
        &mut self,
        dir: &Path,
        name: &str,
        ext: &str,
    ) -> Result<Resolution, Violation> {
        let file = format!("{name}.{ext}");
        if self.conflicts(dir, &file)?.1 {
            self.rename(dir, name, ext)
        } else {
            Ok(self.reserve(dir, file))
        }
    }

    fn rename(&mut self, dir: &Path, name: &str, ext: &str) -> Result<Resolution, Violation> {
        let slot = (dir.to_owned(), key(&format!("{name}.{ext}")));
        let first = self.next_suffix.get(&slot).copied().unwrap_or(1);
        for n in first..=MAX_SUFFIX {
            let file = format!("{name}-{n}.{ext}");
            if self.conflicts(dir, &file)? == (false, false) {
                self.next_suffix.insert(slot, n + 1);
                return Ok(self.reserve(dir, file));
            }
        }
        Err(violation("/filenameTemplate", "name_exhausted"))
    }

    /// `(exists on disk, given to an image of this job)`.
    fn conflicts(&mut self, dir: &Path, file: &str) -> Result<(bool, bool), Violation> {
        if !self.on_disk.contains_key(dir) {
            let listed = list(dir).map_err(|_| violation("/destination", "unreadable"))?;
            self.on_disk.insert(dir.to_owned(), listed);
        }
        let key = key(file);
        Ok((
            self.on_disk.get(dir).is_some_and(|d| d.contains(&key)),
            self.taken.contains(&(dir.to_owned(), key)),
        ))
    }

    fn reserve(&mut self, dir: &Path, file: String) -> Resolution {
        self.taken.insert((dir.to_owned(), key(&file)));
        Resolution::Use(file)
    }

    /// Token substitution; also reports whether the template uses `{original}`.
    /// `template` has passed [`check_template`].
    fn expand(&self, template: &str, ctx: &NameContext, original: &str) -> (String, bool) {
        let mut out = String::new();
        let mut has_original = false;
        let mut rest = template;
        while let Some(i) = rest.find(['{', '}']) {
            out.push_str(&rest[..i]);
            let tail = &rest[i..];
            if tail.starts_with("{{") || tail.starts_with("}}") {
                out.push_str(&tail[..1]);
                rest = &tail[2..];
                continue;
            }
            let end = tail.find('}').unwrap_or(tail.len() - 1);
            let token = &tail[1..end];
            rest = &tail[end + 1..];
            let (name, arg) = match token.split_once(':') {
                Some((name, arg)) => (name, Some(arg)),
                None => (token, None),
            };
            match name {
                "original" | "name" => {
                    has_original = true;
                    out.push_str(original);
                }
                "date" => {
                    let ms = ctx.capture_time_ms.unwrap_or(ctx.mtime_ms);
                    let local = ms.div_euclid(1000) + i64::from((self.utc_offset_s)(ms));
                    push_date(&mut out, arg.unwrap_or("yyyyMMdd"), local);
                }
                "seq" => {
                    let width = seq_width(arg.unwrap_or("000"));
                    let _ = write!(out, "{:0width$}", ctx.seq);
                }
                "camera" => out.push_str(ctx.camera.as_deref().unwrap_or_default()),
                "preset" => out.push_str(ctx.preset.as_deref().unwrap_or_default()),
                "rating" => out.push_str(&ctx.rating.to_string()),
                _ => {}
            }
        }
        out.push_str(rest);
        (out, has_original)
    }
}

fn violation(path: &str, reason: &'static str) -> Violation {
    Violation {
        path: path.into(),
        reason,
    }
}

/// `000` → as wide as the zeros; `3` → 3 (alias `{seq:N}`). Capped at the NTFS name limit.
fn seq_width(arg: &str) -> usize {
    let width = if arg.bytes().all(|b| b == b'0') {
        arg.len()
    } else {
        arg.parse().unwrap_or(usize::MAX)
    };
    width.min(255)
}

/// `secs` is local time since the Unix epoch.
fn push_date(out: &mut String, fmt: &str, secs: i64) {
    let (days, time) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to civil date (H. Hinnant, `civil_from_days`).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let fields = [
        ("yyyy", year, 4),
        ("yy", year.rem_euclid(100), 2),
        ("MM", month, 2),
        ("dd", day, 2),
        ("HH", time / 3600, 2),
        ("mm", time / 60 % 60, 2),
        ("ss", time % 60, 2),
    ];
    let mut rest = fmt;
    while let Some(c) = rest.chars().next() {
        if let Some(&(token, value, width)) = fields.iter().find(|f| rest.starts_with(f.0)) {
            let _ = write!(out, "{value:0width$}");
            rest = &rest[token.len()..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
}

/// Contract §2 steps 1–5.
fn sanitise(raw: &str) -> String {
    let replaced: String = raw
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0'..='\u{1f}' => '_',
            c => c,
        })
        .collect();
    let composed = nfc(&replaced);
    let mut name = composed.trim_end_matches([' ', '.']).to_owned();
    if name.is_empty() {
        return "_".into();
    }
    // Windows reserves the device name even with more extensions: `CON.a.jpg`.
    let base = name.split('.').next().unwrap_or_default().trim_end();
    if is_reserved(base) {
        name.insert(base.len(), '_');
    }
    name
}

fn is_reserved(base: &str) -> bool {
    let upper = base.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(
            upper
                .strip_prefix("COM")
                .or_else(|| upper.strip_prefix("LPT")),
            Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        )
}

fn nfc(s: &str) -> String {
    ComposingNormalizerBorrowed::new_nfc()
        .normalize(s)
        .into_owned()
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Case-insensitive, NFC comparison key.
fn key(file: &str) -> String {
    nfc(file).to_lowercase()
}

/// Keys of the entries of `dir`; a directory that does not exist yet is empty.
fn list(dir: &Path) -> std::io::Result<HashSet<String>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(e) => return Err(e),
    };
    entries
        .map(|e| e.map(|e| key(&e.file_name().to_string_lossy())))
        .collect()
}
