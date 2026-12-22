//! Loading `models.lock.json`: embedded copy, name checks and signed updates.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{Policy, signature};
use crate::runtime::{AiError, Date, ModelLock};

/// The lock embedded at build time; the signed executable protects it.
pub(super) const BUNDLED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/models.lock.json"));

const LOCK_FILE: &str = "models.lock.json";
const SIG_FILE: &str = "models.lock.json.sig";

/// Today in UTC. A clock set before 1970 gives the last date, so approvals count as expired.
pub(super) fn today() -> Result<Date, String> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(u64::MAX, |d| d.as_secs());
    date_from_unix(secs)
}

fn date_from_unix(secs: u64) -> Result<Date, String> {
    const LAST: u64 = 253_402_300_799; // 9999-12-31T23:59:59Z
    // Howard Hinnant's `civil_from_days`, for days since 1970 only.
    let z = secs.min(LAST) / 86_400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}").parse()
}

/// [`ModelLock::parse`] plus the rules the store relies on: unique ids, and names that are safe
/// as one path component.
pub(super) fn parse(bytes: &[u8]) -> Result<ModelLock, AiError> {
    let lock = ModelLock::parse(bytes)?;
    let mut ids = HashSet::new();
    for m in &lock.models {
        if !ids.insert(&m.id) {
            return Err(AiError::Lock(format!("duplicate id {:?}", m.id)));
        }
        let names = m.files.iter().map(|f| &f.name);
        if let Some(bad) = [&m.id, &m.version]
            .into_iter()
            .chain(names)
            .find(|s| !is_path_component(s))
        {
            return Err(AiError::Lock(format!("unsafe name {bad:?}")));
        }
    }
    Ok(lock)
}

/// `<id>/<version>/<file>` is joined onto the model folders, so no separators, drives or `..`.
fn is_path_component(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
        && !s.ends_with('.')
}

/// `major.minor.patch`; a pre-release or build suffix is ignored.
fn version_triple(s: &str) -> Option<[u64; 3]> {
    let core = s.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse().ok());
    let triple = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(triple)
}

/// Checks an update in contract order: signature, schema, `lock_seq`, `min_app_version`.
/// The license gate runs per entry on every use, see `ModelRegistry`.
pub(super) fn check_update(
    lock: &[u8],
    sig: &[u8],
    policy: &Policy,
    current: u64,
) -> Result<ModelLock, AiError> {
    signature::verify(&policy.pubkeys, lock, sig)?;
    let lock = parse(lock)?;
    let offered = lock.lock_seq.unwrap_or(0);
    if offered <= current {
        return Err(AiError::Lock(format!(
            "rollback: lock_seq {offered} is not newer than {current}"
        )));
    }
    if let Some(min) = &lock.min_app_version {
        let bad = |v: &str| AiError::Lock(format!("bad version {v:?}"));
        let app = &policy.app_version;
        if version_triple(app).ok_or_else(|| bad(app))?
            < version_triple(min).ok_or_else(|| bad(min))?
        {
            return Err(AiError::Lock(format!("needs app version {min}")));
        }
    }
    Ok(lock)
}

/// The last applied update as `(lock, signature)`, unverified. `None` if there is none.
pub(super) fn read_cached(store_dir: &Path) -> io::Result<Option<(Vec<u8>, Vec<u8>)>> {
    match fs::read(store_dir.join(LOCK_FILE)) {
        Ok(lock) => Ok(Some((lock, fs::read(store_dir.join(SIG_FILE))?))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// shortcut: a crash between the two renames leaves a pair that fails verification, so the bundled
// lock is used until the next update check; store both in one file if that window matters.
pub(super) fn write_cached(store_dir: &Path, lock: &[u8], sig: &[u8]) -> io::Result<()> {
    fs::create_dir_all(store_dir)?;
    for (name, bytes) in [(LOCK_FILE, lock), (SIG_FILE, sig)] {
        let tmp = store_dir.join(format!("{name}.tmp"));
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(tmp, store_dir.join(name))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::date_from_unix;

    // TC-UNIT-AIRT-009: approval expiry depends on this conversion.
    #[test]
    fn unix_seconds_to_date() {
        for (secs, date) in [
            (0, "1970-01-01"),
            (951_782_400, "2000-02-29"),
            (1_798_675_199, "2026-12-30"),
            (1_798_675_200, "2026-12-31"),
            (4_107_542_400, "2100-03-01"),
            (u64::MAX, "9999-12-31"),
        ] {
            assert_eq!(date_from_unix(secs), date.parse(), "{secs}");
        }
    }
}
