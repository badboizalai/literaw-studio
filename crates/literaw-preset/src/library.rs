//! Preset library: system/user/pack sources, background indexing, accent-folded search,
//! persistent order & favorites (`order.json`), and safe delete via OS Trash (REQ-L01-17).

use crate::xmp::DuplicatePolicy;
use crate::{
    Category, LoadReport, LoadedPreset, MAX_PRESET_BYTES, PACK_PUBKEYS, PackTrust, PresetError,
    PresetFile, PresetGroup, PresetName, load_preset, pack,
};
use icu_normalizer::DecomposingNormalizerBorrowed;
use literaw_io::export::encode::atomic::AtomicFile;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

pub(crate) const PRESET_SUFFIX: &str = ".literaw-preset.json";
const ORDER_FILE_NAME: &str = "order.json";
const ORDER_SCHEMA_VERSION: u32 = 1;
pub(crate) const MAX_WALK_DEPTH: usize = 8;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Origin of a preset in the library (REQ-L01-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PresetSource {
    System,
    User,
    Pack,
}

impl PresetSource {
    const fn rank(self) -> u8 {
        match self {
            Self::System => 0,
            Self::Pack => 1,
            Self::User => 2,
        }
    }
}

/// Source filter for `preset_list` (`contracts/ipc-preset.md` §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PresetSourceFilter {
    #[default]
    All,
    System,
    User,
    Pack,
}

impl PresetSourceFilter {
    const fn matches(self, source: PresetSource) -> bool {
        matches!(
            (self, source),
            (Self::All, _)
                | (Self::System, PresetSource::System)
                | (Self::User, PresetSource::User)
                | (Self::Pack, PresetSource::Pack)
        )
    }
}

/// Localized free-text name for user/pack presets (REQ-L01-23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetNameText {
    pub vi: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en: Option<String>,
}

/// Summary row returned by `preset_list` (`contracts/ipc-preset.md` §1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // Wire contract fields from contracts/ipc-preset.md §1.
pub struct PresetSummary {
    pub id: String,
    pub hash: String,
    pub source: PresetSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_text: Option<PresetNameText>,
    pub category: Category,
    pub tags: Vec<String>,
    pub context: Vec<String>,
    pub avoid_context: Vec<String>,
    pub amount_default: u8,
    pub groups: Vec<PresetGroup>,
    pub experimental: bool,
    pub verified: bool,
    pub readonly: bool,
    pub favorite: bool,
    pub order: u32,
}

/// Query filter for `preset_list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetListFilter {
    #[serde(default)]
    pub source: Option<PresetSourceFilter>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub context: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub favorites_only: Option<bool>,
}

/// Directories backing the three preset sources (REQ-L01-17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryDirs {
    pub system_dir: PathBuf,
    pub user_dir: PathBuf,
    pub packs_dir: PathBuf,
}

/// Errors returned by [`PresetLibrary`] operations.
#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("preset not found")]
    NotFound,
    #[error("preset is read-only")]
    ReadOnly,
    #[error(transparent)]
    InvalidPreset(#[from] PresetError),
    #[error("invalid argument at {path}")]
    InvalidArg { path: &'static str },
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("trash error: {0}")]
    Trash(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OrderFile {
    #[serde(default = "default_order_version")]
    schema_version: u32,
    #[serde(default)]
    order: Vec<String>,
    #[serde(default)]
    favorites: BTreeSet<String>,
}

impl Default for OrderFile {
    fn default() -> Self {
        Self {
            schema_version: ORDER_SCHEMA_VERSION,
            order: Vec::new(),
            favorites: BTreeSet::new(),
        }
    }
}

const fn default_order_version() -> u32 {
    ORDER_SCHEMA_VERSION
}

#[derive(Debug, Clone)]
pub(crate) struct IndexedPreset {
    path: PathBuf,
    pub(crate) summary: PresetSummary,
    /// Pre-folded concatenation of vi/en names, name_key, id, and tags for fast search.
    search_text: String,
    tags_folded: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct LibraryState {
    pub(crate) entries: Vec<IndexedPreset>,
    by_id: HashMap<String, usize>,
    order_file: OrderFile,
}

impl LibraryState {
    /// Replaces the entries of one pack with what is on disk now.
    pub(crate) fn reindex_pack(&mut self, packs_dir: &Path, pack_id: &str, keys: &[[u8; 32]]) {
        self.entries
            .retain(|e| e.summary.pack_id.as_deref() != Some(pack_id));
        let mut discovered = Vec::new();
        discover_pack(&packs_dir.join(pack_id), pack_id, keys, &mut discovered);
        self.entries.extend(discovered.iter().filter_map(load_one));
        self.rebuild_indices();
    }

    fn rebuild_indices(&mut self) {
        let order_rank: HashMap<&str, usize> = self
            .order_file
            .order
            .iter()
            .enumerate()
            .map(|(idx, id)| (id.as_str(), idx))
            .collect();

        self.entries.sort_by(|a, b| {
            let ra = order_rank.get(a.summary.id.as_str()).copied();
            let rb = order_rank.get(b.summary.id.as_str()).copied();
            match (ra, rb) {
                (Some(ia), Some(ib)) => ia.cmp(&ib),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => a
                    .summary
                    .source
                    .rank()
                    .cmp(&b.summary.source.rank())
                    .then_with(|| a.summary.id.cmp(&b.summary.id)),
            }
        });

        self.by_id.clear();
        for (idx, entry) in self.entries.iter_mut().enumerate() {
            entry.summary.order = u32::try_from(idx).unwrap_or(u32::MAX);
            entry.summary.favorite = self.order_file.favorites.contains(&entry.summary.id);
            self.by_id.insert(entry.summary.id.clone(), idx);
        }
    }
}

/// Outcome of [`PresetLibrary::save_imported`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportSave {
    Saved(String),
    /// Nothing written; the id is already in the library.
    Duplicate(String),
}

/// Turns a `crs:Group` value into a folder `save_imported` accepts: invalid characters are
/// dropped, and a group with nothing left means the root folder (REQ-L02-19).
#[must_use]
pub fn import_folder(group: &str) -> Option<String> {
    let mut folder = String::new();
    for segment in group.split('/') {
        let segment: String = segment
            .chars()
            .filter(|c| !c.is_control() && !r#"\:<>"|?*"#.contains(*c))
            .collect();
        let segment = segment
            .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
            .trim_end_matches(|c: char| c == '.' || c.is_whitespace());
        if segment.is_empty() {
            continue;
        }
        let separator = usize::from(!folder.is_empty());
        if folder.len() + separator + segment.len() > 128
            || folder.split('/').count() >= MAX_WALK_DEPTH
        {
            break;
        }
        if separator == 1 {
            folder.push('/');
        }
        folder.push_str(segment);
    }
    (!folder.is_empty()).then_some(folder)
}

/// Preset library managing system, user, and pack presets (REQ-L01-17).
pub struct PresetLibrary {
    pub(crate) dirs: LibraryDirs,
    pub(crate) pack_keys: &'static [[u8; 32]],
    inner: Arc<(Mutex<Option<LibraryState>>, Condvar)>,
}

impl PresetLibrary {
    /// Opens the library and scans all three directories synchronously.
    #[must_use]
    pub fn open(dirs: LibraryDirs) -> Self {
        Self::open_with_keys(dirs, PACK_PUBKEYS)
    }

    /// [`Self::open`] with other pack signing keys, for tests. The app only trusts
    /// [`PACK_PUBKEYS`] (REQ-L01-21).
    #[must_use]
    pub fn open_with_keys(dirs: LibraryDirs, pack_keys: &'static [[u8; 32]]) -> Self {
        pack::recover(&dirs.packs_dir);
        let state = scan_all(&dirs, pack_keys);
        Self {
            dirs,
            pack_keys,
            inner: Arc::new((Mutex::new(Some(state)), Condvar::new())),
        }
    }

    /// Opens the library and scans all three directories on a background thread so startup is
    /// non-blocking (REQ-L01-17).
    #[must_use]
    pub fn open_background(dirs: LibraryDirs) -> Self {
        let inner = Arc::new((Mutex::new(None), Condvar::new()));
        let bg_inner = Arc::clone(&inner);
        let bg_dirs = dirs.clone();
        let spawn = std::thread::Builder::new()
            .name("preset-library-scan".to_owned())
            .spawn(move || {
                pack::recover(&bg_dirs.packs_dir);
                let state = scan_all(&bg_dirs, PACK_PUBKEYS);
                let mut guard = bg_inner.0.lock().unwrap_or_else(PoisonError::into_inner);
                *guard = Some(state);
                bg_inner.1.notify_all();
            });
        if spawn.is_err() {
            // Fallback to synchronous scan if OS refuses to spawn a thread.
            pack::recover(&dirs.packs_dir);
            let state = scan_all(&dirs, PACK_PUBKEYS);
            let mut guard = inner.0.lock().unwrap_or_else(PoisonError::into_inner);
            *guard = Some(state);
            inner.1.notify_all();
        }
        Self {
            dirs,
            pack_keys: PACK_PUBKEYS,
            inner,
        }
    }

    pub(crate) fn lock_ready(&self) -> MutexGuard<'_, Option<LibraryState>> {
        let mut guard = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        while guard.is_none() {
            guard = self
                .inner
                .1
                .wait(guard)
                .unwrap_or_else(PoisonError::into_inner);
        }
        guard
    }

    fn order_path(&self) -> PathBuf {
        self.dirs.user_dir.join(ORDER_FILE_NAME)
    }

    /// Rescans all three directories and reloads `order.json`.
    pub fn refresh(&self) {
        let state = scan_all(&self.dirs, self.pack_keys);
        let mut guard = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = Some(state);
        self.inner.1.notify_all();
    }

    /// Lists presets matching `filter`, ordered by persistent user order.
    #[must_use]
    pub fn list(&self, filter: &PresetListFilter) -> Vec<PresetSummary> {
        let guard = self.lock_ready();
        let Some(state) = guard.as_ref() else {
            return Vec::new();
        };

        let source_filter = filter.source.unwrap_or(PresetSourceFilter::All);
        let fav_only = filter.favorites_only.unwrap_or(false);
        let tag_folded = filter.tag.as_deref().map(fold_search_text);
        let query_folded = filter.text.as_deref().map(fold_search_text);
        let tokens: Vec<&str> = query_folded
            .as_deref()
            .map(|q| q.split_whitespace().collect())
            .unwrap_or_default();

        state
            .entries
            .iter()
            .filter(|entry| {
                if !source_filter.matches(entry.summary.source) {
                    return false;
                }
                if fav_only && !entry.summary.favorite {
                    return false;
                }
                if let Some(folder) = &filter.folder
                    && entry.summary.folder.as_deref() != Some(folder.as_str())
                {
                    return false;
                }
                if let Some(tag) = &tag_folded
                    && !tag.is_empty()
                    && !entry.tags_folded.iter().any(|t| t == tag)
                {
                    return false;
                }
                if let Some(ctx) = &filter.context
                    && !entry.summary.context.iter().any(|c| c == ctx)
                {
                    return false;
                }
                if !tokens.is_empty() && !tokens.iter().all(|tok| entry.search_text.contains(tok)) {
                    return false;
                }
                true
            })
            .map(|entry| entry.summary.clone())
            .collect()
    }

    /// Looks up a verified pack member by its original relative path, returning the installed
    /// summary (whose id may have changed on import) and validated preset metadata.
    #[must_use]
    pub fn verified_pack_preset(
        &self,
        pack_id: &str,
        relative_path: &str,
    ) -> Option<(PresetSummary, PresetFile)> {
        let path = self.dirs.packs_dir.join(pack_id).join(relative_path);
        let guard = self.lock_ready();
        let state = guard.as_ref()?;
        let entry = state.entries.iter().find(|entry| {
            entry.summary.verified
                && entry.summary.pack_id.as_deref() == Some(pack_id)
                && entry.path == path
        })?;
        let loaded = load_preset(&read_bounded(&entry.path).ok()?).ok()?;
        if loaded.report.readonly_newer || loaded.file.id != entry.summary.id {
            return None;
        }
        Some((entry.summary.clone(), loaded.file))
    }

    /// Loads and validates a single preset by id.
    ///
    /// # Errors
    /// [`LibraryError::NotFound`], [`LibraryError::InvalidPreset`], or [`LibraryError::Io`].
    pub fn get(&self, preset_id: &str) -> Result<LoadedPreset, LibraryError> {
        let path = {
            let guard = self.lock_ready();
            let state = guard.as_ref().ok_or(LibraryError::NotFound)?;
            let idx = *state.by_id.get(preset_id).ok_or(LibraryError::NotFound)?;
            state.entries[idx].path.clone()
        };
        let bytes = read_bounded(&path)?;
        Ok(load_preset(&bytes)?)
    }

    /// Bytes of the sample image packaged with a system or pack preset (REQ-L01-19); `None` if it
    /// has none, or none that can be read.
    ///
    /// # Errors
    /// Same as [`Self::get`].
    pub fn thumbnail(&self, preset_id: &str) -> Result<Option<Vec<u8>>, LibraryError> {
        let Some(path) = self.get(preset_id)?.file.thumbnail else {
            return Ok(None);
        };
        let root = {
            let guard = self.lock_ready();
            let state = guard.as_ref().ok_or(LibraryError::NotFound)?;
            let idx = *state.by_id.get(preset_id).ok_or(LibraryError::NotFound)?;
            let summary = &state.entries[idx].summary;
            match (summary.source, &summary.pack_id) {
                (PresetSource::System, _) => self.dirs.system_dir.clone(),
                (PresetSource::Pack, Some(pack)) => self.dirs.packs_dir.join(pack),
                _ => return Ok(None),
            }
        };
        if !pack::is_safe_path(&path) {
            return Ok(None);
        }
        Ok(read_bounded(&root.join(path))
            .ok()
            .filter(|bytes| bytes.len() <= MAX_PRESET_BYTES))
    }

    /// Validates and imports a `.literaw-preset.json` file into the user directory.
    ///
    /// # Errors
    /// [`LibraryError::InvalidPreset`], [`LibraryError::NotFound`], or [`LibraryError::Io`].
    pub fn import_file(&self, path: &Path) -> Result<(String, LoadReport), LibraryError> {
        let raw_bytes = read_bounded(path)?;
        let mut loaded = load_preset(&raw_bytes)?;

        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;

        let bytes_to_write = if state.by_id.contains_key(&loaded.file.id) {
            let new_id = unique_user_id(&raw_bytes, &state.by_id);
            loaded.file.id = new_id;
            serde_json::to_vec_pretty(&loaded.file).map_err(io::Error::other)?
        } else {
            raw_bytes
        };

        let dest = self
            .dirs
            .user_dir
            .join(format!("{}{PRESET_SUFFIX}", loaded.file.id));
        atomic_write(&dest, &bytes_to_write)?;

        let id = loaded.file.id.clone();
        let report = loaded.report.clone();
        let entry = build_indexed_entry(
            dest,
            &bytes_to_write,
            loaded,
            PresetSource::User,
            None,
            None,
            false,
        );
        state.entries.push(entry);
        state.rebuild_indices();
        Ok((id, report))
    }

    /// Saves a preset built by the `.xmp` importer, keeping its content-derived `x_` id
    /// (REQ-L02-19). `Replace` overwrites the existing file where it is.
    ///
    /// # Errors
    /// [`LibraryError::ReadOnly`] when replacing a system or pack preset, or an invalid preset,
    /// folder or write.
    pub fn save_imported(
        &self,
        mut preset: PresetFile,
        folder: Option<&str>,
        on_duplicate: DuplicatePolicy,
    ) -> Result<ImportSave, LibraryError> {
        let mut folder = folder.map(validate_folder).transpose()?;
        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;
        let mut replaced = None;
        if let Some(&index) = state.by_id.get(&preset.id) {
            match on_duplicate {
                DuplicatePolicy::Ask | DuplicatePolicy::Skip => {
                    return Ok(ImportSave::Duplicate(preset.id));
                }
                DuplicatePolicy::Replace => {
                    if state.entries[index].summary.readonly {
                        return Err(LibraryError::ReadOnly);
                    }
                    folder.clone_from(&state.entries[index].summary.folder);
                    replaced = Some(index);
                }
                DuplicatePolicy::KeepBoth => {
                    let mut suffix: u32 = 2;
                    while state.by_id.contains_key(&format!("{}_{suffix}", preset.id)) {
                        suffix += 1;
                    }
                    preset.id = format!("{}_{suffix}", preset.id);
                }
            }
        }
        let bytes = serde_json::to_vec_pretty(&preset).map_err(io::Error::other)?;
        let loaded = load_preset(&bytes)?;
        let id = loaded.file.id.clone();
        let dest = if let Some(index) = replaced {
            let path = state.entries[index].path.clone();
            atomic_write(&path, &bytes)?;
            path
        } else {
            let dir = prepare_save_folder(&self.dirs.user_dir, folder.as_deref())?;
            let mut output = AtomicFile::create(&dir, &format!("{id}{PRESET_SUFFIX}"))?;
            output.write_all(&bytes)?;
            output.commit(false)?
        };
        let entry = build_indexed_entry(
            dest,
            &bytes,
            loaded,
            PresetSource::User,
            None,
            folder,
            false,
        );
        match replaced {
            Some(index) => state.entries[index] = entry,
            None => state.entries.push(entry),
        }
        state.rebuild_indices();
        Ok(ImportSave::Saved(id))
    }

    /// Assigns a user ID and atomically writes and indexes a new preset in the selected folder.
    ///
    /// # Errors
    /// Returns an error if the preset, folder, or write is invalid.
    pub fn save_user(
        &self,
        mut preset: Value,
        folder: Option<&str>,
    ) -> Result<String, LibraryError> {
        let folder = folder
            .filter(|f| !f.is_empty())
            .map(validate_folder)
            .transpose()?;
        preset.sort_all_objects();
        let seed = serde_json::to_vec(&preset).map_err(io::Error::other)?;
        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;
        let id = unique_user_id(&seed, &state.by_id);
        let fields = preset
            .as_object_mut()
            .ok_or(LibraryError::InvalidArg { path: "preset" })?;
        fields.insert("id".into(), Value::String(id.clone()));
        preset.sort_all_objects();
        let bytes = serde_json::to_vec(&preset).map_err(io::Error::other)?;
        let loaded = load_preset(&bytes)?;

        let dir = prepare_save_folder(&self.dirs.user_dir, folder.as_deref())?;
        let file_name = format!("{id}{PRESET_SUFFIX}");
        let mut output = AtomicFile::create(&dir, &file_name)?;
        output.write_all(&bytes)?;
        let dest = output.commit(false)?;
        state.entries.push(build_indexed_entry(
            dest,
            &bytes,
            loaded,
            PresetSource::User,
            None,
            folder,
            false,
        ));
        state.rebuild_indices();
        Ok(id)
    }

    /// Renames a user preset (system/pack presets are read-only).
    ///
    /// # Errors
    /// [`LibraryError::NotFound`], [`LibraryError::ReadOnly`], [`LibraryError::InvalidArg`], or
    /// [`LibraryError::Io`].
    pub fn rename(&self, preset_id: &str, name: PresetNameText) -> Result<(), LibraryError> {
        validate_name(&name)?;
        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;
        let idx = *state.by_id.get(preset_id).ok_or(LibraryError::NotFound)?;
        if state.entries[idx].summary.readonly
            || state.entries[idx].summary.source != PresetSource::User
        {
            return Err(LibraryError::ReadOnly);
        }

        let path = state.entries[idx].path.clone();
        let folder = state.entries[idx].summary.folder.clone();
        let old_bytes = read_bounded(&path)?;
        let mut loaded = load_preset(&old_bytes)?;
        loaded.file.name = PresetName::Text {
            vi: name.vi,
            en: name.en,
        };
        let new_bytes = serde_json::to_vec_pretty(&loaded.file).map_err(io::Error::other)?;
        atomic_write(&path, &new_bytes)?;

        let updated = build_indexed_entry(
            path,
            &new_bytes,
            loaded,
            PresetSource::User,
            None,
            folder,
            false,
        );
        state.entries[idx] = updated;
        state.rebuild_indices();
        Ok(())
    }

    /// Toggles favorite status for any preset (stored in user `order.json`).
    ///
    /// # Errors
    /// [`LibraryError::NotFound`] or [`LibraryError::Io`].
    pub fn set_favorite(&self, preset_id: &str, favorite: bool) -> Result<(), LibraryError> {
        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;
        if !state.by_id.contains_key(preset_id) {
            return Err(LibraryError::NotFound);
        }
        if favorite {
            state.order_file.favorites.insert(preset_id.to_owned());
        } else {
            state.order_file.favorites.remove(preset_id);
        }
        save_order_file(&self.order_path(), &state.order_file)?;
        state.rebuild_indices();
        Ok(())
    }

    /// Moves a user preset to a subfolder (or root when `folder` is `None`).
    ///
    /// # Errors
    /// [`LibraryError::NotFound`], [`LibraryError::ReadOnly`], [`LibraryError::InvalidArg`], or
    /// [`LibraryError::Io`].
    pub fn move_to_folder(
        &self,
        preset_id: &str,
        folder: Option<&str>,
    ) -> Result<(), LibraryError> {
        let normalized_folder = match folder {
            Some(f) if !f.is_empty() => Some(validate_folder(f)?),
            _ => None,
        };
        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;
        let idx = *state.by_id.get(preset_id).ok_or(LibraryError::NotFound)?;
        if state.entries[idx].summary.source != PresetSource::User {
            return Err(LibraryError::ReadOnly);
        }

        let old_path = state.entries[idx].path.clone();
        let file_name = old_path
            .file_name()
            .ok_or(LibraryError::InvalidArg { path: "folder" })?
            .to_owned();
        let target_dir = match &normalized_folder {
            Some(f) => self.dirs.user_dir.join(f),
            None => self.dirs.user_dir.clone(),
        };
        let new_path = target_dir.join(file_name);
        if new_path != old_path {
            fs::create_dir_all(&target_dir)?;
            fs::rename(&old_path, &new_path)?;
        }
        state.entries[idx].path = new_path;
        state.entries[idx].summary.folder = normalized_folder;
        Ok(())
    }

    /// Persists a new ordering of preset ids in `order.json`.
    ///
    /// # Errors
    /// [`LibraryError::Io`].
    pub fn reorder(&self, preset_ids: &[String]) -> Result<(), LibraryError> {
        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;

        let mut seen = BTreeSet::new();
        let mut new_order = Vec::with_capacity(preset_ids.len());
        for id in preset_ids {
            if seen.insert(id.clone()) {
                new_order.push(id.clone());
            }
        }
        for id in &state.order_file.order {
            if seen.insert(id.clone()) {
                new_order.push(id.clone());
            }
        }
        state.order_file.order = new_order;
        save_order_file(&self.order_path(), &state.order_file)?;
        state.rebuild_indices();
        Ok(())
    }

    /// Moves a user preset to the OS Trash (system/pack presets are read-only).
    ///
    /// # Errors
    /// [`LibraryError::NotFound`], [`LibraryError::ReadOnly`], [`LibraryError::Trash`], or
    /// [`LibraryError::Io`].
    pub fn delete(&self, preset_id: &str) -> Result<(), LibraryError> {
        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;
        let idx = *state.by_id.get(preset_id).ok_or(LibraryError::NotFound)?;
        if state.entries[idx].summary.source != PresetSource::User {
            return Err(LibraryError::ReadOnly);
        }

        let path = state.entries[idx].path.clone();
        trash::delete(&path).map_err(|e| LibraryError::Trash(e.to_string()))?;

        state.entries.remove(idx);
        let removed_fav = state.order_file.favorites.remove(preset_id);
        let prev_len = state.order_file.order.len();
        state.order_file.order.retain(|id| id != preset_id);
        if removed_fav || state.order_file.order.len() != prev_len {
            let _ = save_order_file(&self.order_path(), &state.order_file);
        }
        state.rebuild_indices();
        Ok(())
    }
}

/// Normalizes and folds text for accent-insensitive Vietnamese/Latin search (NFD + strip marks +
/// `đ`/`Đ` -> `d` + lowercase).
#[must_use]
pub fn fold_search_text(input: &str) -> String {
    let nfd = DecomposingNormalizerBorrowed::new_nfd();
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in nfd.normalize_iter(input.chars()) {
        if is_combining_mark(ch) {
            continue;
        }
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
            continue;
        }
        prev_space = false;
        match ch {
            'đ' | 'Đ' => out.push('d'),
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

const fn is_combining_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

fn validate_name(name: &PresetNameText) -> Result<(), LibraryError> {
    if name.vi.trim().is_empty() || name.vi.chars().count() > 80 {
        return Err(LibraryError::InvalidArg { path: "name" });
    }
    if name.en.as_ref().is_some_and(|e| e.chars().count() > 80) {
        return Err(LibraryError::InvalidArg { path: "name" });
    }
    Ok(())
}

fn validate_folder(folder: &str) -> Result<String, LibraryError> {
    if folder.len() > 128
        || folder.contains('\\')
        || folder.starts_with('/')
        || folder.ends_with('/')
    {
        return Err(LibraryError::InvalidArg { path: "folder" });
    }
    let mut segments = Vec::new();
    for seg in folder.split('/') {
        if seg.is_empty()
            || seg == "."
            || seg == ".."
            || seg.chars().any(|c| c.is_control() || c == ':')
        {
            return Err(LibraryError::InvalidArg { path: "folder" });
        }
        segments.push(seg);
    }
    Ok(segments.join("/"))
}

fn prepare_save_folder(root: &Path, folder: Option<&str>) -> Result<PathBuf, LibraryError> {
    let invalid = LibraryError::InvalidArg { path: "folder" };
    if folder.is_some_and(|f| {
        let mut segments = f.split('/');
        segments.clone().count() > MAX_WALK_DEPTH
            || segments.any(|s| s.starts_with('.') || s.ends_with(['.', ' ']))
    }) {
        return Err(invalid);
    }
    fs::create_dir_all(root)?;
    let mut dir = root.canonicalize()?;
    for segment in folder.into_iter().flat_map(|f| f.split('/')) {
        let child = dir.join(segment);
        match fs::create_dir(&child) {
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            result => result?,
        }
        if child.canonicalize()? != child || !child.is_dir() {
            return Err(invalid);
        }
        dir = child;
    }
    Ok(folder.map_or_else(|| root.to_path_buf(), |folder| root.join(folder)))
}

pub(crate) fn read_bounded(path: &Path) -> Result<Vec<u8>, LibraryError> {
    let file = File::open(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            LibraryError::NotFound
        } else {
            LibraryError::Io(e)
        }
    })?;
    let mut buf = Vec::new();
    let limit = u64::try_from(MAX_PRESET_BYTES + 1).unwrap_or(u64::MAX);
    file.take(limit).read_to_end(&mut buf)?;
    Ok(buf)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), io::Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("preset");
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{name}.tmp.{}.{seq}", std::process::id()));
    let write_res = (|| -> io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

fn load_order_file(path: &Path) -> OrderFile {
    let Ok(bytes) = fs::read(path) else {
        return OrderFile::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn save_order_file(path: &Path, order: &OrderFile) -> Result<(), io::Error> {
    let bytes = serde_json::to_vec_pretty(order).map_err(io::Error::other)?;
    atomic_write(path, &bytes)
}

pub(crate) fn unique_user_id(bytes: &[u8], existing: &HashMap<String, usize>) -> String {
    let mut salt: u32 = 0;
    loop {
        let mut hasher = blake3::Hasher::new();
        hasher.update(bytes);
        if salt > 0 {
            hasher.update(&salt.to_le_bytes());
        }
        let hex = hasher.finalize().to_hex();
        let candidate = format!("u_{}", &hex[..16]);
        if !existing.contains_key(&candidate) {
            return candidate;
        }
        salt = salt.wrapping_add(1);
    }
}

struct DiscoveredFile {
    path: PathBuf,
    source: PresetSource,
    pack_id: Option<String>,
    folder: Option<String>,
    verified: bool,
}

fn scan_all(dirs: &LibraryDirs, pack_keys: &[[u8; 32]]) -> LibraryState {
    let mut state = LibraryState {
        entries: Vec::new(),
        by_id: HashMap::new(),
        order_file: load_order_file(&dirs.user_dir.join(ORDER_FILE_NAME)),
    };

    let mut discovered = Vec::new();
    discover_tree(
        &dirs.system_dir,
        &dirs.system_dir,
        PresetSource::System,
        None,
        true,
        0,
        &mut discovered,
    );
    discover_packs(&dirs.packs_dir, pack_keys, &mut discovered);
    discover_tree(
        &dirs.user_dir,
        &dirs.user_dir,
        PresetSource::User,
        None,
        false,
        0,
        &mut discovered,
    );

    let loaded = load_discovered_parallel(&discovered);
    let mut seen_ids = BTreeSet::new();
    for entry in loaded.into_iter().flatten() {
        if seen_ids.insert(entry.summary.id.clone()) {
            state.entries.push(entry);
        }
    }

    state.rebuild_indices();
    state
}

fn load_one(item: &DiscoveredFile) -> Option<IndexedPreset> {
    let bytes = read_bounded(&item.path).ok()?;
    let loaded = load_preset(&bytes).ok()?;
    Some(build_indexed_entry(
        item.path.clone(),
        &bytes,
        loaded,
        item.source,
        item.pack_id.clone(),
        item.folder.clone(),
        item.verified,
    ))
}

fn load_discovered_parallel(items: &[DiscoveredFile]) -> Vec<Option<IndexedPreset>> {
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(8);
    if workers <= 1 || items.len() < 32 {
        return items.iter().map(load_one).collect();
    }
    let chunk_size = items.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(chunk_size)
            .map(|chunk| scope.spawn(move || chunk.iter().map(load_one).collect::<Vec<_>>()))
            .collect();
        let mut out = Vec::with_capacity(items.len());
        for handle in handles {
            if let Ok(part) = handle.join() {
                out.extend(part);
            }
        }
        out
    })
}

fn discover_packs(packs_dir: &Path, keys: &[[u8; 32]], out: &mut Vec<DiscoveredFile>) {
    let Ok(read_dir) = fs::read_dir(packs_dir) else {
        return;
    };
    let mut pack_dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let Some(pack_id) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if pack_id.starts_with('.') {
            continue;
        }
        pack_dirs.push((pack_id, path));
    }
    pack_dirs.sort_by(|a, b| a.0.cmp(&b.0));

    for (pack_id, pack_root) in pack_dirs {
        discover_pack(&pack_root, &pack_id, keys, out);
    }
}

fn discover_pack(root: &Path, pack_id: &str, keys: &[[u8; 32]], out: &mut Vec<DiscoveredFile>) {
    let verified = pack::installed_trust(root, keys) == PackTrust::Verified;
    discover_tree(
        root,
        root,
        PresetSource::Pack,
        Some(pack_id),
        verified,
        0,
        out,
    );
}

#[allow(clippy::too_many_arguments)]
fn discover_tree(
    root: &Path,
    current: &Path,
    source: PresetSource,
    pack_id: Option<&str>,
    verified: bool,
    depth: usize,
    out: &mut Vec<DiscoveredFile>,
) {
    if depth > MAX_WALK_DEPTH {
        return;
    }
    let Ok(read_dir) = fs::read_dir(current) else {
        return;
    };
    let mut children: Vec<(PathBuf, fs::FileType)> = Vec::new();
    for entry in read_dir.flatten() {
        if let Ok(ft) = entry.file_type() {
            children.push((entry.path(), ft));
        }
    }
    children.sort_by(|a, b| a.0.cmp(&b.0));

    for (path, ft) in children {
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            let hidden = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with('.'));
            if !hidden {
                discover_tree(root, &path, source, pack_id, verified, depth + 1, out);
            }
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let is_preset = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(PRESET_SUFFIX));
        if !is_preset {
            continue;
        }
        let folder = relative_folder(root, &path);
        out.push(DiscoveredFile {
            path,
            source,
            pack_id: pack_id.map(str::to_owned),
            folder,
            verified,
        });
    }
}

fn relative_folder(root: &Path, file_path: &Path) -> Option<String> {
    let parent = file_path.parent()?;
    let rel = parent.strip_prefix(root).ok()?;
    if rel.as_os_str().is_empty() {
        return None;
    }
    let joined: Vec<&str> = rel
        .components()
        .filter_map(|c| c.as_os_str().to_str())
        .collect();
    if joined.is_empty() {
        None
    } else {
        Some(joined.join("/"))
    }
}

fn build_indexed_entry(
    path: PathBuf,
    bytes: &[u8],
    loaded: LoadedPreset,
    source: PresetSource,
    pack_id: Option<String>,
    folder: Option<String>,
    verified: bool,
) -> IndexedPreset {
    let file = loaded.file;
    let hash = blake3::hash(bytes).to_hex().to_string();
    let (name_key, name_text) = match file.name {
        PresetName::Key { key } => (Some(key), None),
        PresetName::Text { vi, en } => (None, Some(PresetNameText { vi, en })),
    };

    let mut search_parts = Vec::with_capacity(4 + file.tags.len());
    if let Some(key) = &name_key {
        search_parts.push(fold_search_text(key));
    }
    if let Some(text) = &name_text {
        search_parts.push(fold_search_text(&text.vi));
        if let Some(en) = &text.en {
            search_parts.push(fold_search_text(en));
        }
    }
    search_parts.push(fold_search_text(&file.id));
    let tags_folded: Vec<String> = file.tags.iter().map(|t| fold_search_text(t)).collect();
    for tf in &tags_folded {
        search_parts.push(tf.clone());
    }
    let search_text = search_parts.join(" ");

    let readonly = source != PresetSource::User || loaded.report.readonly_newer;
    let summary = PresetSummary {
        id: file.id,
        hash,
        source,
        pack_id,
        folder,
        name_key,
        name_text,
        category: file.category,
        tags: file.tags,
        context: file.context,
        avoid_context: file.avoid_context,
        amount_default: file.amount_default,
        groups: file.groups,
        experimental: file.provenance.experimental,
        verified,
        readonly,
        favorite: false,
        order: 0,
    };

    IndexedPreset {
        path,
        summary,
        search_text,
        tags_folded,
    }
}
