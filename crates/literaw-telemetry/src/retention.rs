//! Startup retention cleanup for log files and crash reports (SPEC-F06 T-F06-12).
//!
//! * Logs (REQ-F06-01): `literaw-<yyyymmdd>-<n>.jsonl`, keep ≤ 7 newest and ≤ 7 days old.
//! * Crashes (REQ-F06-17): `*-panic.json` and `*.dmp` (+ optional `*.dmp.json` sidecar),
//!   keep ≤ 10 newest reports and ≤ 30 days old. Non-crash files (e.g. `ledger.json`) are untouched.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Default retention limits from SPEC-F06 (REQ-F06-01, REQ-F06-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub max_log_files: usize,
    pub max_log_age_days: u32,
    pub max_crash_reports: usize,
    pub max_crash_age_days: u32,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            max_log_files: 7,
            max_log_age_days: 7,
            max_crash_reports: 10,
            max_crash_age_days: 30,
        }
    }
}

/// Summary of startup cleanup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub logs_removed: usize,
    pub crashes_removed: usize,
}

/// Run both log and crash retention cleanup at startup. Best-effort: never panics on missing
/// directories or I/O errors.
#[must_use]
pub fn cleanup_on_startup(
    logs_dir: &Path,
    crash_dir: &Path,
    policy: &RetentionPolicy,
    now: SystemTime,
) -> CleanupReport {
    CleanupReport {
        logs_removed: cleanup_logs(logs_dir, policy.max_log_files, policy.max_log_age_days, now),
        crashes_removed: cleanup_crashes(
            crash_dir,
            policy.max_crash_reports,
            policy.max_crash_age_days,
            now,
        ),
    }
}

/// Remove expired or excess `literaw-<yyyymmdd>-<n>.jsonl` files in `logs_dir`.
/// Returns the number of files removed.
#[must_use]
pub fn cleanup_logs(
    logs_dir: &Path,
    max_files: usize,
    max_age_days: u32,
    now: SystemTime,
) -> usize {
    let Ok(rd) = fs::read_dir(logs_dir) else {
        return 0;
    };
    let mut logs: Vec<(i64, u32, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let (day, n) = parse_log_name(&name)?;
            Some((day, n, e.path()))
        })
        .collect();
    logs.sort_by_key(|(day, n, _)| (*day, *n));

    let today = day_number(now);
    let age = i64::from(max_age_days);
    let mut removed = 0;
    let mut keep = Vec::with_capacity(logs.len());
    for (day, n, path) in logs {
        if today - day > age {
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        } else {
            keep.push((day, n, path));
        }
    }
    let excess = keep.len().saturating_sub(max_files);
    for (_, _, path) in keep.into_iter().take(excess) {
        if fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Remove expired or excess crash reports in `crash_dir`.
/// A native minidump (`<id>.dmp`) and its sidecar (`<id>.dmp.json`) are counted and removed
/// as a single report. Returns the number of reports removed.
#[must_use]
pub fn cleanup_crashes(
    crash_dir: &Path,
    max_reports: usize,
    max_age_days: u32,
    now: SystemTime,
) -> usize {
    let Ok(rd) = fs::read_dir(crash_dir) else {
        return 0;
    };
    let mut groups: BTreeMap<String, (SystemTime, Vec<PathBuf>)> = BTreeMap::new();
    for entry in rd.filter_map(Result::ok) {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Some(key) = crash_report_key(&name) else {
            continue;
        };
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH);
        let path = entry.path();
        groups
            .entry(key)
            .and_modify(|(ts, paths)| {
                if mtime > *ts {
                    *ts = mtime;
                }
                paths.push(path.clone());
            })
            .or_insert_with(|| (mtime, vec![path]));
    }

    let max_age = Duration::from_secs(u64::from(max_age_days) * 86_400);
    let mut removed = 0;
    let mut keep: Vec<(SystemTime, String, Vec<PathBuf>)> = Vec::with_capacity(groups.len());
    for (key, (mtime, paths)) in groups {
        let expired = now.duration_since(mtime).is_ok_and(|age| age > max_age);
        if expired {
            if remove_all(&paths) {
                removed += 1;
            }
        } else {
            keep.push((mtime, key, paths));
        }
    }

    // Oldest first; tie-break by key so ordering is deterministic.
    keep.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let excess = keep.len().saturating_sub(max_reports);
    for (_, _, paths) in keep.into_iter().take(excess) {
        if remove_all(&paths) {
            removed += 1;
        }
    }
    removed
}

fn remove_all(paths: &[PathBuf]) -> bool {
    let mut any = false;
    for p in paths {
        if fs::remove_file(p).is_ok() {
            any = true;
        }
    }
    any
}

fn crash_report_key(name: &str) -> Option<String> {
    if let Some(stem) = name.strip_suffix("-panic.json")
        && !stem.is_empty()
    {
        return Some(format!("panic:{stem}"));
    }
    if let Some(stem) = name.strip_suffix(".dmp.json")
        && !stem.is_empty()
    {
        return Some(format!("native:{stem}"));
    }
    if let Some(stem) = name.strip_suffix(".dmp")
        && !stem.is_empty()
    {
        return Some(format!("native:{stem}"));
    }
    None
}

fn parse_log_name(name: &str) -> Option<(i64, u32)> {
    let rest = name.strip_prefix("literaw-")?.strip_suffix(".jsonl")?;
    let (date, n) = rest.split_once('-')?;
    if date.len() != 8 {
        return None;
    }
    let y: i64 = date[..4].parse().ok()?;
    let m: i64 = date[4..6].parse().ok()?;
    let d: i64 = date[6..].parse().ok()?;
    Some((days_from_civil(y, m, d), n.parse().ok()?))
}

fn day_number(t: SystemTime) -> i64 {
    let secs = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_secs()).unwrap_or(i64::MAX),
    };
    secs.div_euclid(86_400)
}

// Howard Hinnant's civil-to-days algorithm (UTC).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
