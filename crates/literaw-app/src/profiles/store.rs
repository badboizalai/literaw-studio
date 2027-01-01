//! Profile registry: builtin profiles, user `.lrprofile.json` files, and local DCP resolution
//! shared by preview and export (SPEC-P04 T-P04-14, T-P04-22).
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::SystemTime;

use literaw_color::ColorError;
use literaw_color::dcp::{DcpLimits, parse_dcp};
use literaw_color::lrprofile::LrProfile;
use literaw_core::nodes::color_base::{ProfileLoader, ProfileResolveError, ResolvedProfile};
use tauri::{AppHandle, Manager, Runtime};

use super::commands::{ProfilesDir, hex, read_capped};

const CAMERA_MATRIX: &str =
    include_str!("../../../../assets/profiles/camera_matrix.lrprofile.json");
const VN_NEUTRAL: &str = include_str!("../../../../assets/profiles/vn_neutral.lrprofile.json");

#[derive(Debug, Default)]
pub struct ProfileStore {
    by_id: BTreeMap<String, Arc<LrProfile>>,
}

impl ProfileStore {
    /// Builds the store from the bundled `camera_matrix` and `vn_neutral` assets.
    ///
    /// # Errors
    /// Returns `ColorError::ProfileInvalid` if a bundled asset fails validation.
    pub fn builtin() -> Result<Self, ColorError> {
        let mut s = Self::default();
        s.insert_json(CAMERA_MATRIX.as_bytes())?;
        s.insert_json(VN_NEUTRAL.as_bytes())?;
        Ok(s)
    }

    /// Validates and inserts. A file may not replace an existing id.
    ///
    /// # Errors
    /// Returns `ColorError::ProfileInvalid` on parse/validation failure or a duplicate id.
    pub fn insert_json(&mut self, bytes: &[u8]) -> Result<Arc<LrProfile>, ColorError> {
        let p = Arc::new(LrProfile::from_json(bytes)?);
        if self.by_id.contains_key(&p.id) {
            return Err(ColorError::ProfileInvalid("duplicate_id"));
        }
        self.by_id.insert(p.id.clone(), Arc::clone(&p));
        Ok(p)
    }

    /// Loads every `*.lrprofile.json` in `dir`; per-file failures are returned, not fatal.
    ///
    /// # Errors
    /// Returns an I/O error only if `dir` itself cannot be listed.
    pub fn load_dir(&mut self, dir: &Path) -> std::io::Result<Vec<(PathBuf, ColorError)>> {
        let mut failed = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let is_profile = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".lrprofile.json"));
            if !is_profile {
                continue;
            }
            let res = read_lrprofile(&path).and_then(|bytes| self.insert_json(&bytes));
            if let Err(e) = res {
                failed.push((path, e));
            }
        }
        Ok(failed)
    }

    /// All profiles, ordered by id.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<LrProfile>> {
        self.by_id.values()
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Arc<LrProfile>> {
        self.by_id.get(id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn of(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        meta.is_file().then(|| Self {
            path: path.to_path_buf(),
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

/// Process-local cache of parsed DCP / `.lrprofile.json` profiles keyed by `(dir, id)` and
/// validated against file length + mtime (REQ-P04-20).
#[derive(Debug, Clone)]
struct CachedProfile {
    stamp: FileStamp,
    profile: ResolvedProfile,
}

#[derive(Debug, Default)]
struct ProfileCache {
    entries: Mutex<HashMap<(PathBuf, String), CachedProfile>>,
}

impl ProfileCache {
    /// Resolves `id` from builtin assets, `<dir>/lrprofile/*.lrprofile.json`, or
    /// `<dir>/dcp/<hash>.dcp`. Negative lookups are never cached so newly imported profiles are
    /// visible immediately.
    ///
    /// # Errors
    /// Returns [`ProfileResolveError::NotFound`] when no profile matches `id`, or
    /// [`ProfileResolveError::Invalid`] when a matching profile file is corrupt or fails checks.
    fn resolve(
        &self,
        dir: Option<&Path>,
        id: &str,
    ) -> Result<ResolvedProfile, ProfileResolveError> {
        if let Some(builtin) = builtin_resolved(id)? {
            return Ok(builtin);
        }
        let Some(dir) = dir else {
            return Err(ProfileResolveError::NotFound(id.to_owned()));
        };
        let key = (dir.to_path_buf(), id.to_owned());
        if let Some(cached) = self
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned()
            && FileStamp::of(&cached.stamp.path).as_ref() == Some(&cached.stamp)
        {
            return Ok(cached.profile);
        }
        let (stamp, profile) = if let Some(expected_hex) = id.strip_prefix("dcp:") {
            resolve_dcp(dir, id, expected_hex)?
        } else {
            resolve_lrprofile(dir, id)?
        };
        if let Some(stamp) = stamp
            && FileStamp::of(&stamp.path).as_ref() == Some(&stamp)
        {
            let mut guard = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            if guard.len() >= 128 {
                guard.clear();
            }
            guard.insert(
                key,
                CachedProfile {
                    stamp,
                    profile: profile.clone(),
                },
            );
        }
        Ok(profile)
    }
}

/// Shared local profile resolver for preview and export (CHG-0095, T-P04-22).
/// Looks up [`ProfilesDir`] lazily from Tauri state so mount order does not matter.
pub fn render_loader<R: Runtime>(app: &AppHandle<R>) -> ProfileLoader {
    app.manage(ProfileCache::default());
    let app = app.clone();
    Arc::new(move |id| {
        let dir = app.try_state::<ProfilesDir>();
        app.state::<ProfileCache>()
            .resolve(dir.as_ref().map(|d| d.0.as_path()), id)
    })
}

fn builtin_resolved(id: &str) -> Result<Option<ResolvedProfile>, ProfileResolveError> {
    static BUILTINS: OnceLock<Result<BTreeMap<String, ResolvedProfile>, ColorError>> =
        OnceLock::new();
    let map = BUILTINS.get_or_init(|| {
        ProfileStore::builtin()?
            .iter()
            .map(|profile| {
                Ok((
                    profile.id.clone(),
                    ResolvedProfile::from_lrprofile(profile)?,
                ))
            })
            .collect()
    });
    Ok(map.as_ref().map_err(Clone::clone)?.get(id).cloned())
}

fn resolve_dcp(
    dir: &Path,
    id: &str,
    expected_hex: &str,
) -> Result<(Option<FileStamp>, ResolvedProfile), ProfileResolveError> {
    if !(16..=64).contains(&expected_hex.len())
        || !expected_hex
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(ProfileResolveError::Invalid(ColorError::DcpInvalid(
            "invalid profile id",
        )));
    }
    let dcp_dir = dir.join("dcp");
    let exact = dcp_dir.join(format!("{expected_hex}.dcp"));
    let path = if exact.is_file() {
        exact
    } else if expected_hex.len() < 64 {
        find_dcp_prefix(&dcp_dir, expected_hex)
            .ok_or_else(|| ProfileResolveError::NotFound(id.to_owned()))?
    } else {
        return Err(ProfileResolveError::NotFound(id.to_owned()));
    };
    let stamp = FileStamp::of(&path);
    let lim = DcpLimits::default();
    let bytes = read_capped(&path, lim.max_bytes).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            ProfileResolveError::NotFound(id.to_owned())
        } else {
            ProfileResolveError::Invalid(ColorError::DcpInvalid("read"))
        }
    })?;
    let dcp = parse_dcp(&bytes, &lim)?;
    if !hex(&dcp).starts_with(expected_hex) {
        return Err(ProfileResolveError::Invalid(ColorError::DcpInvalid(
            "hash mismatch",
        )));
    }
    let resolved = ResolvedProfile::from_dcp(&dcp)?;
    Ok((stamp, resolved))
}

fn find_dcp_prefix(dcp_dir: &Path, prefix: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dcp_dir).ok()?;
    let mut found = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let matches = path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
            n.strip_suffix(".dcp")
                .is_some_and(|stem| stem.starts_with(prefix))
        });
        if matches && path.is_file() {
            if found.is_some() {
                return None;
            }
            found = Some(path);
        }
    }
    found
}

fn resolve_lrprofile(
    dir: &Path,
    id: &str,
) -> Result<(Option<FileStamp>, ResolvedProfile), ProfileResolveError> {
    let lr_dir = dir.join("lrprofile");
    let entries = match fs::read_dir(&lr_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(ProfileResolveError::NotFound(id.to_owned()));
        }
        Err(_) => {
            return Err(ProfileResolveError::Invalid(ColorError::ProfileInvalid(
                "read",
            )));
        }
    };
    let expected_name = format!("{id}.lrprofile.json");
    let mut matching_err: Option<ColorError> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".lrprofile.json") || !path.is_file() {
            continue;
        }
        let stamp = FileStamp::of(&path);
        let parsed = read_lrprofile(&path).and_then(|bytes| LrProfile::from_json(&bytes));
        match parsed {
            Ok(profile) if profile.id == id => {
                let resolved = ResolvedProfile::from_lrprofile(&profile)?;
                return Ok((stamp, resolved));
            }
            Ok(_) => {}
            Err(err) if name == expected_name => {
                matching_err = Some(err);
            }
            Err(_) => {}
        }
    }
    if let Some(err) = matching_err {
        return Err(ProfileResolveError::Invalid(err));
    }
    Err(ProfileResolveError::NotFound(id.to_owned()))
}

fn read_lrprofile(path: &Path) -> Result<Vec<u8>, ColorError> {
    // Two maximum-size tables occupy less than 3 MiB in base64.
    const MAX_BYTES: usize = 8 * 1024 * 1024;
    if !path.is_file() {
        return Err(ColorError::ProfileInvalid("read"));
    }
    let bytes = read_capped(path, MAX_BYTES).map_err(|_| ColorError::ProfileInvalid("read"))?;
    if bytes.len() > MAX_BYTES {
        return Err(ColorError::ProfileInvalid("file_size"));
    }
    Ok(bytes)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn profile_cache_rejects_bad_dcp_ids_and_hash_tampering() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = ProfileCache::default();
        assert!(cache.resolve(None, "vn_neutral").is_ok());
        assert!(cache.resolve(None, "camera_matrix").is_ok());

        for bad in ["dcp:../secret", "dcp:short", "dcp:ZZZZZZZZZZZZZZZZ"] {
            assert!(
                matches!(
                    cache.resolve(Some(tmp.path()), bad),
                    Err(ProfileResolveError::Invalid(ColorError::DcpInvalid(_)))
                ),
                "bad id {bad} must fail validation"
            );
        }

        let dcp_dir = tmp.path().join("dcp");
        fs::create_dir_all(&dcp_dir).unwrap();
        let (_, bytes) = dcp_gen::dcp_syn_valid().remove(0);
        // Stored under the wrong hash filename → rejected on hash mismatch.
        let fake_hex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        fs::write(dcp_dir.join(format!("{fake_hex}.dcp")), &bytes).unwrap();
        assert!(matches!(
            cache.resolve(Some(tmp.path()), &format!("dcp:{fake_hex}")),
            Err(ProfileResolveError::Invalid(ColorError::DcpInvalid(
                "hash mismatch"
            )))
        ));

        // Corrupt `.lrprofile.json` matching the requested id reports Invalid.
        let lr_dir = tmp.path().join("lrprofile");
        fs::create_dir_all(&lr_dir).unwrap();
        fs::write(lr_dir.join("camera_bad.lrprofile.json"), b"{not json").unwrap();
        assert!(matches!(
            cache.resolve(Some(tmp.path()), "camera_bad"),
            Err(ProfileResolveError::Invalid(ColorError::ProfileInvalid(_)))
        ));
    }
}
