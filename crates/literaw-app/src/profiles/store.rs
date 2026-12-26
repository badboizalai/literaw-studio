//! Profile registry: builtin profiles plus user `.lrprofile.json` files.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use literaw_color::ColorError;
use literaw_color::lrprofile::LrProfile;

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
            let res = std::fs::read(&path)
                .map_err(|_| ColorError::ProfileInvalid("read"))
                .and_then(|bytes| self.insert_json(&bytes));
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
