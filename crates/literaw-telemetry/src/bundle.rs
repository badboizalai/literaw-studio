//! Diagnostics bundle: preview and zip (SPEC-F06 T-F06-10, REQ-F06-13/14).
//!
//! Only rotated logs, panic reports, a system summary and the settings go in (the minidump when
//! asked). Every text goes through the [`Redactor`] a second time, on decoded JSON strings, and a
//! string the final PII scan still flags is replaced whole.
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;

use crate::panic::rfc3339;
use crate::redact::Redactor;

/// REQ-F06-14. Applied to the uncompressed content, so the zip is under it too.
pub const MAX_BUNDLE_BYTES: u64 = 20 * 1024 * 1024;
const MANIFEST_RESERVE: u64 = 64 * 1024;
const MAX_LOG_FILES: usize = 7;
const MAX_CRASH_FILES: usize = 10;
const PREVIEW_BYTES: usize = 4096;
const REMOVED: &str = "<redacted>";

#[derive(Debug, thiserror::Error)]
pub enum BundleError {
    #[error("diagnostics bundle io: {0}")]
    Io(#[from] io::Error),
    #[error("diagnostics bundle serialisation: {0}")]
    Json(#[from] serde_json::Error),
    #[error("diagnostics bundle zip: {0}")]
    Zip(#[from] zip::result::ZipError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundleKind {
    Manifest,
    System,
    Settings,
    Log,
    PanicReport,
    MinidumpMeta,
    Minidump,
}

impl BundleKind {
    /// Wire name used by `manifest.json`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manifest => "manifest",
            Self::System => "system",
            Self::Settings => "settings",
            Self::Log => "log",
            Self::PanicReport => "panic_report",
            Self::MinidumpMeta => "minidump_meta",
            Self::Minidump => "minidump",
        }
    }
}

pub struct BundleInput {
    /// The log directory in effect (REQ-F06-19).
    pub logs_dir: PathBuf,
    pub crash_dir: PathBuf,
    pub app_version: String,
    pub system: Value,
    /// Raw settings; redacted here, and `license` is dropped.
    pub settings: Value,
    pub redactor: Redactor,
    pub include_minidump: bool,
}

/// One entry of the preview list.
#[derive(Debug, Clone)]
pub struct BundleItem {
    pub path_in_zip: String,
    pub kind: BundleKind,
    pub bytes: u64,
    /// First 4 KB of the redacted text; `None` for the minidump.
    pub text_preview: Option<String>,
}

struct Entry {
    path: String,
    kind: BundleKind,
    data: Vec<u8>,
}

/// The files and text that [`create`] would pack now.
///
/// # Errors
/// Serialisation failure; unreadable source files are left out.
pub fn preview(input: &BundleInput, now: SystemTime) -> Result<Vec<BundleItem>, BundleError> {
    Ok(build(input, now)?
        .into_iter()
        .map(|e| BundleItem {
            text_preview: (e.kind != BundleKind::Minidump).then(|| {
                String::from_utf8_lossy(&e.data[..e.data.len().min(PREVIEW_BYTES)])
                    .trim_end_matches('\u{fffd}')
                    .to_owned()
            }),
            bytes: e.data.len() as u64,
            path_in_zip: e.path,
            kind: e.kind,
        })
        .collect())
}

/// Write `literaw-diagnostics-<ts>.zip` into `dest_dir` without ever replacing a file.
///
/// # Errors
/// `dest_dir` is not writable, or serialisation/compression fails (no partial file is left).
pub fn create(
    input: &BundleInput,
    dest_dir: &Path,
    now: SystemTime,
) -> Result<PathBuf, BundleError> {
    let entries = build(input, now)?;
    let stamp = rfc3339(now).replace(['-', ':'], "");
    let (path, file) = create_new(dest_dir, &stamp)?;
    write_zip(file, &entries).inspect_err(|_| {
        let _ = fs::remove_file(&path);
    })?;
    Ok(path)
}

/// A new file; `-2`, `-3`… is added when the name is taken.
fn create_new(dir: &Path, stamp: &str) -> io::Result<(PathBuf, fs::File)> {
    let mut n = 1_u32;
    loop {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let path = dir.join(format!("literaw-diagnostics-{stamp}{suffix}.zip"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(e) => return Err(e),
        }
    }
}

fn write_zip(file: fs::File, entries: &[Entry]) -> Result<(), BundleError> {
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for entry in entries {
        zip.start_file(entry.path.as_str(), options)?;
        zip.write_all(&entry.data)?;
    }
    zip.finish()?.sync_all()?;
    Ok(())
}

/// Entries collected so far and the bytes still free.
struct Pack<'a> {
    redactor: &'a Redactor,
    entries: Vec<Entry>,
    left: u64,
}

impl Pack<'_> {
    /// False (and nothing added) when the entry does not fit.
    fn push(&mut self, path: String, kind: BundleKind, data: Vec<u8>) -> bool {
        let Some(left) = self.left.checked_sub(data.len() as u64) else {
            return false;
        };
        self.left = left;
        self.entries.push(Entry { path, kind, data });
        true
    }

    fn push_text(&mut self, path: String, kind: BundleKind, source: &Path) {
        if let Ok(bytes) = fs::read(source) {
            let data = scrub_text(self.redactor, &String::from_utf8_lossy(&bytes));
            self.push(path, kind, data);
        }
    }

    /// The dump is binary and packed as is; only its metadata sidecar can be redacted.
    fn push_dump(&mut self, name: &str, source: &Path) {
        let Ok(data) = fs::read(source) else { return };
        if !self.push(format!("crash/{name}"), BundleKind::Minidump, data) {
            return;
        }
        let meta = source.with_extension("dmp.json");
        if fs::symlink_metadata(&meta).is_ok_and(|m| m.is_file()) {
            let path = format!("crash/{name}.json");
            self.push_text(path, BundleKind::MinidumpMeta, &meta);
        }
    }
}

/// All entries, `manifest.json` first.
fn build(input: &BundleInput, now: SystemTime) -> Result<Vec<Entry>, BundleError> {
    let r = &input.redactor;
    let mut pack = Pack {
        redactor: r,
        entries: Vec::new(),
        left: MAX_BUNDLE_BYTES - MANIFEST_RESERVE,
    };

    let mut system = input.system.clone();
    scrub(r, "", &mut system);
    pack.push(
        "system.json".into(),
        BundleKind::System,
        serde_json::to_vec_pretty(&system)?,
    );

    let mut settings = input.settings.clone();
    if let Some(map) = settings.as_object_mut() {
        map.remove("license");
    }
    scrub(r, "", &mut settings);
    pack.push(
        "settings.redacted.json".into(),
        BundleKind::Settings,
        serde_json::to_vec_pretty(&settings)?,
    );

    for (name, path) in newest(&input.crash_dir, MAX_CRASH_FILES, |n| {
        n.ends_with("-panic.json").then(|| n.to_owned())
    }) {
        pack.push_text(format!("crash/{name}"), BundleKind::PanicReport, &path);
    }

    let mut dumps = if input.include_minidump {
        newest(&input.crash_dir, MAX_CRASH_FILES, |n| {
            Path::new(n)
                .extension()
                .is_some_and(|e| e == "dmp")
                .then(|| n.to_owned())
        })
    } else {
        Vec::new()
    }
    .into_iter();
    // The newest dump goes in before the logs; older ones take what is left.
    if let Some((name, path)) = dumps.next() {
        pack.push_dump(&name, &path);
    }
    for (name, path) in newest(&input.logs_dir, MAX_LOG_FILES, log_key) {
        let Ok(bytes) = fs::read(path) else { continue };
        let mut data = Vec::with_capacity(bytes.len());
        for line in String::from_utf8_lossy(&bytes).lines() {
            data.extend(scrub_text(r, line));
            data.push(b'\n');
        }
        // Newest first: the first file that does not fit loses its oldest lines, older ones go.
        let cut = tail_start(&data, pack.left);
        data.drain(..cut);
        if !data.is_empty() {
            pack.push(format!("logs/{name}"), BundleKind::Log, data);
        }
        if cut > 0 {
            break;
        }
    }
    for (name, path) in dumps {
        pack.push_dump(&name, &path);
    }

    let mut entries = pack.entries;
    let items: Vec<Value> = entries
        .iter()
        .map(|e| {
            json!({
                "path": e.path,
                "kind": e.kind.as_str(),
                "bytes": e.data.len(),
                "sha256": Sha256::digest(&e.data).iter().fold(String::new(), |mut s, b| {
                    let _ = write!(s, "{b:02x}");
                    s
                }),
            })
        })
        .collect();
    let manifest = json!({
        "schema_version": 1,
        "created_at": rfc3339(now),
        "app_version": input.app_version,
        "redaction": { "rules_version": 1, "second_pass": true, "pii_scan_hits": 0 },
        "include_minidump": input.include_minidump,
        "total_bytes": entries.iter().map(|e| e.data.len()).sum::<usize>(),
        "items": items,
    });
    entries.insert(
        0,
        Entry {
            path: "manifest.json".into(),
            kind: BundleKind::Manifest,
            data: serde_json::to_vec_pretty(&manifest)?,
        },
    );
    Ok(entries)
}

/// Offset of the first whole line from which the rest of `data` fits in `max` bytes.
fn tail_start(data: &[u8], max: u64) -> usize {
    let max = usize::try_from(max).unwrap_or(usize::MAX);
    let Some(over) = data.len().checked_sub(max).filter(|o| *o > 0) else {
        return 0;
    };
    data[over - 1..]
        .iter()
        .position(|b| *b == b'\n')
        .map_or(data.len(), |i| over + i)
}

/// Sort key of `literaw-<yyyymmdd>-<n>.jsonl`, zero-padded so text order is age order.
fn log_key(name: &str) -> Option<String> {
    let (day, n) = name
        .strip_prefix("literaw-")?
        .strip_suffix(".jsonl")?
        .split_once('-')?;
    Some(format!("{day}-{:010}", n.parse::<u32>().ok()?))
}

/// Up to `max` regular files (no symlinks) with a manifest-safe name that `key` accepts, newest first.
fn newest(dir: &Path, max: usize, key: impl Fn(&str) -> Option<String>) -> Vec<(String, PathBuf)> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(String, String, PathBuf)> = read
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let safe = name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
            let k = safe.then(|| key(&name)).flatten()?;
            Some((k, name, e.path()))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found
        .into_iter()
        .take(max)
        .map(|(_, name, path)| (name, path))
        .collect()
}

/// One JSON document or log line; text that does not parse is kept as a redacted `raw` string.
fn scrub_text(r: &Redactor, text: &str) -> Vec<u8> {
    let value = serde_json::from_str::<Value>(text).map_or_else(
        // Undo JSON escaping so paths look like paths to the redactor and the scan.
        |_| json!({ "raw": scrub_str(r, "raw", &text.replace(r"\\", r"\")) }),
        |mut v| {
            scrub(r, "", &mut v);
            v
        },
    );
    value.to_string().into_bytes()
}

fn scrub(r: &Redactor, key: &str, value: &mut Value) {
    match value {
        Value::String(s) => *s = scrub_str(r, key, s),
        Value::Array(a) => a.iter_mut().for_each(|v| scrub(r, key, v)),
        Value::Object(map) => {
            *map = std::mem::take(map)
                .into_iter()
                .map(|(k, mut v)| {
                    scrub(r, &k, &mut v);
                    (scrub_str(r, "", &k), v)
                })
                .collect::<Map<_, _>>();
        }
        _ => {}
    }
}

fn scrub_str(r: &Redactor, key: &str, s: &str) -> String {
    if is_version_value(key, s) {
        return s.to_owned();
    }
    let b = s.as_bytes();
    let absolute = s.starts_with('/')
        || s.starts_with(r"\\")
        || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && b"\\/".contains(&b[2]));
    // A value that is one path is redacted whole, spaces included.
    let out = if absolute {
        r.redact_path(s)
    } else {
        r.redact_text(s)
    };
    if has_pii(&out) {
        REMOVED.to_owned()
    } else {
        out
    }
}

/// Driver/app versions look like IPv4 addresses (redaction-rules §3 whitelists them by key).
pub(crate) fn is_version_value(key: &str, s: &str) -> bool {
    (key.contains("version") || key.contains("driver") || key == "build")
        && s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

/// Final PII scan (redaction-rules §3).
pub(crate) fn has_pii(s: &str) -> bool {
    static PATHS: OnceLock<Option<Regex>> = OnceLock::new();
    static OTHER: OnceLock<Option<Regex>> = OnceLock::new();
    let paths =
        PATHS.get_or_init(|| Regex::new(r"(?i:\b[a-z]:\\)|\\\\|/(?:home|Users|mnt/[a-z])/").ok());
    let other = OTHER
        .get_or_init(|| Regex::new(r"[\w.+-]+@[\w-]+\.[\w.]+|\b(?:\d{1,3}\.){3}\d{1,3}\b").ok());
    // Fail closed if a pattern ever stops compiling.
    let (Some(paths), Some(other)) = (paths, other) else {
        return true;
    };
    // The regex crate has no look-ahead, so "not followed by a hash" is checked by hand.
    paths.find_iter(s).any(|m| !s[m.end()..].starts_with("<h:")) || other.is_match(s)
}
