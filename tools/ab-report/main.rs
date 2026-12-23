//! Writes `ab-report.json`: LibRaw vs `rawler` differences per file (AC-P01-13).
//!
//! `cargo run -p literaw-raw --features rawler --example ab-report -- ab-report.json <file|dir>...`

use std::path::{Path, PathBuf};

use anyhow::{Context, ensure};
use literaw_raw::rawler_ab::{FileReport, compare_file};
use literaw_raw::{DecodeLimits, RawSource};
use tokio_util::sync::CancellationToken;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let out = args
        .next()
        .context("usage: ab-report <out.json> <file|dir>...")?;
    // A forgotten output argument must not overwrite the first RAW.
    ensure!(
        out.extension().is_some_and(|e| e == "json"),
        "output must be a .json file"
    );

    let mut files = Vec::new();
    for path in args {
        if path.is_dir() {
            for entry in std::fs::read_dir(&path)? {
                let entry = entry?.path();
                if entry.is_file() {
                    files.push(entry);
                }
            }
        } else {
            files.push(path);
        }
    }
    ensure!(!files.is_empty(), "no input files");
    files.sort();

    let report: Vec<FileReport> = files.iter().map(|f| report_file(f)).collect();
    std::fs::write(&out, serde_json::to_vec_pretty(&report)?)?;
    let clean = report
        .iter()
        .filter(|r| r.errors.is_empty() && r.diffs.is_empty())
        .count();
    println!("{clean}/{} files identical", report.len());
    Ok(())
}

/// Only the file name goes into the report: full paths can identify the user.
fn report_file(path: &Path) -> FileReport {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    match RawSource::open(path, &DecodeLimits::default(), &CancellationToken::new()) {
        Ok(src) => compare_file(&name, &src),
        Err(e) => FileReport {
            file: name,
            errors: vec![format!("open: {e}")],
            diffs: Vec::new(),
        },
    }
}
