//! `.literaw-pack` files (REQ-L01-20, REQ-L01-21): bounded zip reading, sha256 manifest, publisher
//! signature, all-or-nothing install and uninstall, export.
//!
//! Nothing in a pack is trusted. Every problem in one is a [`PresetError`] whose `pointer` is the
//! path of the offending file inside the pack (empty = the whole pack).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ed25519_dalek::{Signature, VerifyingKey};
use literaw_core::library::luts::{LutLibrary, LutLibraryError};
use literaw_io::export::encode::atomic::AtomicFile;
use literaw_io::lut::{LutRecord, cube, lutbin};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::library::{MAX_WALK_DEPTH, PRESET_SUFFIX, read_bounded, unique_user_id};
use crate::{
    AssetRef, LibraryError, LutAssetError, MAX_PRESET_BYTES, PresetError, PresetFile,
    PresetLibrary, PresetName, import_lut_asset, load_preset, needs_pack_skin_protect_warning,
};

pub const PACK_SCHEMA_VERSION: u32 = 1;
pub const PACK_MAX_ENTRIES: usize = 2000;
pub const PACK_MAX_UNCOMPRESSED: u64 = 256 << 20;
pub const PACK_MAX_RATIO: u64 = 100;
/// Publisher keys that make a pack "verified", separate from the updater and model keys.
// shortcut: no key exists yet, so every pack is unverified; embed it once Release creates it.
pub const PACK_PUBKEYS: &[[u8; 32]] = &[];

const MANIFEST: &str = "pack.json";
const SIGNATURE: &str = "pack.sig";
const MAX_MANIFEST_BYTES: u64 = 1 << 20;
const MAX_PATH_BYTES: usize = 128;
/// Zip headers of a pack at every limit stay below this.
const MAX_ZIP_OVERHEAD: u64 = 2 << 20;
const STAGING_PREFIX: &str = ".tmp-";
const REPLACED_PREFIX: &str = ".old-";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PackManifest {
    pub pack_schema_version: u32,
    #[schemars(regex(pattern = r"^[a-z0-9_]{1,64}$"))]
    pub id: String,
    pub version: String,
    pub name: PresetName,
    /// Every file except `pack.json` and `pack.sig`.
    pub files: Vec<PackFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_app_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PackFile {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}

/// `Verified` only when `pack.sig` matches a publisher key embedded in the app (REQ-L01-21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PackTrust {
    Verified,
    Unverified,
}

/// Outcome of [`PresetLibrary::import_pack`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackImport {
    Installed {
        pack_id: String,
        imported: usize,
        trust: PackTrust,
    },
    /// The pack is sound but its source is unknown. Nothing was written.
    NeedsConfirmation { pack_id: String },
}

struct PackPreset {
    path: String,
    bytes: Vec<u8>,
    file: PresetFile,
}

struct OpenPack<R> {
    zip: ZipArchive<R>,
    manifest: PackManifest,
    manifest_bytes: Vec<u8>,
    signature: Option<Vec<u8>>,
    trust: PackTrust,
}

fn invalid(reason: &'static str, pointer: &str) -> LibraryError {
    LibraryError::InvalidPreset(PresetError {
        reason,
        pointer: pointer.to_owned(),
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn check_signature(keys: &[[u8; 32]], manifest: &[u8], signature: Option<&[u8]>) -> PackTrust {
    let valid = signature
        .and_then(|sig| Signature::from_slice(sig).ok())
        .is_some_and(|sig| {
            keys.iter()
                .filter_map(|key| VerifyingKey::from_bytes(key).ok())
                .any(|key| key.verify_strict(manifest, &sig).is_ok())
        });
    if valid {
        PackTrust::Verified
    } else {
        PackTrust::Unverified
    }
}

/// Trust label of an installed pack. The files were checked at install time and LUT ids are
/// rewritten there, so only the manifest signature is checked again.
pub(crate) fn installed_trust(root: &Path, keys: &[[u8; 32]]) -> PackTrust {
    match (
        read_bounded(&root.join(MANIFEST)),
        read_bounded(&root.join(SIGNATURE)),
    ) {
        (Ok(manifest), Ok(signature)) => check_signature(keys, &manifest, Some(&signature)),
        _ => PackTrust::Unverified,
    }
}

fn valid_pack_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
        && !is_device_name(id)
}

/// Windows opens a device, not a file, for these names, whatever the extension.
fn is_device_name(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()))
}

/// Relative, `/`-separated, and the same file on every OS.
pub(crate) fn is_safe_path(path: &str) -> bool {
    path.len() <= MAX_PATH_BYTES
        && path.split('/').count() <= MAX_WALK_DEPTH
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && !segment.starts_with('.')
                && !segment.ends_with('.')
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
                && !is_device_name(segment)
        })
}

/// File names in the archive, after checking every entry.
fn check_entries<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
) -> Result<BTreeSet<String>, LibraryError> {
    const TYPE_MASK: u32 = 0o170_000;
    if zip.len() > PACK_MAX_ENTRIES {
        return Err(invalid("too_many_entries", ""));
    }
    let mut files = BTreeSet::new();
    let mut folded = BTreeSet::new();
    for index in 0..zip.len() {
        let entry = zip
            .by_index_raw(index)
            .map_err(|_| invalid("invalid_zip", ""))?;
        let raw = std::str::from_utf8(entry.name_raw()).map_err(|_| invalid("unsafe_path", ""))?;
        let (name, is_dir) = raw
            .strip_suffix('/')
            .map_or((raw, false), |name| (name, true));
        if !is_safe_path(name) {
            return Err(invalid("unsafe_path", ""));
        }
        let file_type = entry.unix_mode().map_or(0, |mode| mode & TYPE_MASK);
        if entry.encrypted() || !matches!(file_type, 0 | 0o100_000 | 0o040_000) {
            return Err(invalid("unsupported_entry", name));
        }
        if is_dir {
            continue;
        }
        if !folded.insert(name.to_ascii_lowercase()) {
            return Err(invalid("duplicate_path", name));
        }
        files.insert(name.to_owned());
    }
    // A file cannot also be the folder of another file.
    for name in &folded {
        if name
            .match_indices('/')
            .any(|(end, _)| folded.contains(&name[..end]))
        {
            return Err(invalid("duplicate_path", name));
        }
    }
    Ok(files)
}

fn read_entry<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
    max: u64,
) -> Result<Vec<u8>, LibraryError> {
    let entry = zip
        .by_name(name)
        .map_err(|_| invalid("invalid_zip", name))?;
    let mut bytes = Vec::new();
    entry
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid("invalid_zip", name))?;
    if bytes.len() as u64 > max {
        return Err(invalid("file_too_large", name));
    }
    Ok(bytes)
}

impl<R: Read + Seek> OpenPack<R> {
    /// Checks the entry list, the manifest and the limits. File contents are checked by
    /// [`Self::extract`], which never inflates more than the sizes accepted here.
    fn open(mut src: R, keys: &[[u8; 32]]) -> Result<Self, LibraryError> {
        let packed = src.seek(SeekFrom::End(0))?;
        if packed > PACK_MAX_UNCOMPRESSED + MAX_ZIP_OVERHEAD {
            return Err(invalid("pack_too_large", ""));
        }
        let mut zip = ZipArchive::new(src).map_err(|_| invalid("invalid_zip", ""))?;
        let mut unlisted = check_entries(&mut zip)?;
        if !unlisted.remove(MANIFEST) {
            return Err(invalid("missing_manifest", MANIFEST));
        }
        let manifest_bytes = read_entry(&mut zip, MANIFEST, MAX_MANIFEST_BYTES)?;
        let signature = unlisted
            .remove(SIGNATURE)
            .then(|| read_entry(&mut zip, SIGNATURE, MAX_MANIFEST_BYTES))
            .transpose()?;
        let manifest: PackManifest = serde_json::from_slice(&manifest_bytes)
            .map_err(|_| invalid("invalid_manifest", MANIFEST))?;
        if manifest.pack_schema_version != PACK_SCHEMA_VERSION {
            return Err(invalid("unsupported_version", MANIFEST));
        }
        if !valid_pack_id(&manifest.id) {
            return Err(invalid("invalid_id", MANIFEST));
        }
        let mut total = manifest_bytes.len() as u64;
        for file in &manifest.files {
            if !unlisted.remove(&file.path) {
                return Err(invalid("missing_file", MANIFEST));
            }
            total = total.saturating_add(file.bytes);
        }
        if let Some(extra) = unlisted.first() {
            return Err(invalid("unlisted_file", extra));
        }
        if total > PACK_MAX_UNCOMPRESSED {
            return Err(invalid("pack_too_large", ""));
        }
        // Against the real file size: per-entry sizes in the zip can lie or overlap.
        if total > packed.saturating_mul(PACK_MAX_RATIO) {
            return Err(invalid("ratio_too_high", ""));
        }
        let trust = check_signature(keys, &manifest_bytes, signature.as_deref());
        Ok(Self {
            zip,
            manifest,
            manifest_bytes,
            signature,
            trust,
        })
    }

    /// Verifies every file against the manifest, writing them under `dest` when given.
    fn extract(&mut self, dest: Option<&Path>) -> Result<Vec<PackPreset>, LibraryError> {
        let mut presets = Vec::new();
        let mut ids = BTreeSet::new();
        for file in &self.manifest.files {
            let path = file.path.as_str();
            let is_preset = path.ends_with(PRESET_SUFFIX);
            if is_preset && file.bytes > MAX_PRESET_BYTES as u64 {
                return Err(invalid("max_bytes_exceeded", path));
            }
            let mut out = dest.map(|dir| create_file(&dir.join(path))).transpose()?;
            let mut entry = self
                .zip
                .by_name(path)
                .map_err(|_| invalid("invalid_zip", path))?
                .take(file.bytes + 1);
            let mut hasher = Sha256::new();
            let mut size = 0_u64;
            let mut bytes = Vec::new();
            let mut buf = vec![0_u8; 64 * 1024];
            loop {
                let n = entry
                    .read(&mut buf)
                    .map_err(|_| invalid("invalid_zip", path))?;
                if n == 0 {
                    break;
                }
                size += n as u64;
                hasher.update(&buf[..n]);
                if is_preset {
                    bytes.extend_from_slice(&buf[..n]);
                }
                if let Some(out) = &mut out {
                    out.write_all(&buf[..n])?;
                }
            }
            if size != file.bytes {
                return Err(invalid("size_mismatch", path));
            }
            if hex(&hasher.finalize()) != file.sha256 {
                return Err(invalid("hash_mismatch", path));
            }
            if let Some(out) = out {
                out.sync_all()?;
            }
            if is_preset {
                let file = load_preset(&bytes)
                    .map_err(|err| invalid(err.reason, path))?
                    .file;
                if !ids.insert(file.id.clone()) {
                    return Err(invalid("duplicate_id", path));
                }
                presets.push(PackPreset {
                    path: path.to_owned(),
                    bytes,
                    file,
                });
            }
        }
        if presets.is_empty() {
            return Err(invalid("no_presets", ""));
        }
        for preset in &presets {
            if let Some(lut) = &preset.file.assets.lut
                && !self.manifest.files.iter().any(|f| f.path == lut.file)
            {
                return Err(invalid("missing_file", &preset.path));
            }
        }
        Ok(presets)
    }
}

/// Fully checks an untrusted pack without writing anything.
///
/// # Errors
/// [`LibraryError::InvalidPreset`] for the first problem found, or [`LibraryError::Io`].
pub fn check_pack<R: Read + Seek>(
    src: R,
    keys: &[[u8; 32]],
) -> Result<(PackManifest, PackTrust), LibraryError> {
    let mut pack = OpenPack::open(src, keys)?;
    pack.extract(None)?;
    Ok((pack.manifest, pack.trust))
}

fn create_file(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    File::create_new(path)
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn remove_if_present(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// A hidden folder next to the installed packs, removed on drop. The library scan skips it.
struct Staging(PathBuf);

impl Staging {
    fn reserve(packs_dir: &Path) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        Self(packs_dir.join(format!("{STAGING_PREFIX}{}-{seq}", std::process::id())))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // Best effort: `recover` clears leftovers. After an install it was renamed away.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Finishes or undoes what a killed install or uninstall left behind.
pub(crate) fn recover(packs_dir: &Path) {
    let Ok(entries) = fs::read_dir(packs_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with(STAGING_PREFIX) {
            let _ = fs::remove_dir_all(entry.path());
        } else if let Some(id) = name.strip_prefix(REPLACED_PREFIX) {
            let installed = packs_dir.join(id);
            let _ = if installed.exists() {
                fs::remove_dir_all(entry.path())
            } else {
                fs::rename(entry.path(), installed)
            };
        }
    }
}

/// LUTs added by an install that has not finished; removed again on drop.
struct NewLuts {
    library: LutLibrary,
    existing: BTreeSet<String>,
    added: Vec<String>,
}

impl NewLuts {
    fn open(dir: &Path) -> Result<Self, LibraryError> {
        let library = LutLibrary::open(dir).map_err(lut_library_error)?;
        let existing = library
            .list()
            .map_err(lut_library_error)?
            .iter()
            .filter_map(|record| record["id"].as_str().map(str::to_owned))
            .collect();
        Ok(Self {
            library,
            existing,
            added: Vec::new(),
        })
    }

    fn import(&mut self, preset: &mut PackPreset, src: &[u8]) -> Result<(), LibraryError> {
        let imported = import_lut_asset(&mut preset.file, src, &self.library).map_err(|err| {
            if let LutAssetError::Library(err) = err {
                lut_library_error(err)
            } else {
                invalid("invalid_lut_asset", &preset.path)
            }
        })?;
        if let Some(id) = imported
            && self.existing.insert(id.clone())
        {
            self.added.push(id);
        }
        Ok(())
    }
}

impl Drop for NewLuts {
    fn drop(&mut self) {
        for id in &self.added {
            let _ = self.library.remove(id);
        }
    }
}

fn lut_library_error(err: LutLibraryError) -> LibraryError {
    LibraryError::Io(match err {
        LutLibraryError::Io(err) => err,
        LutLibraryError::Index(err) => io::Error::other(err),
    })
}

impl PresetLibrary {
    /// Installs a `.literaw-pack` completely or not at all. An installed pack with the same id is
    /// replaced. A preset whose id is already used outside this pack gets a new id, so a pack
    /// never hides another preset. Embedded LUTs go to the LUT library at `lut_dir`.
    ///
    /// # Errors
    /// [`LibraryError::NotFound`], [`LibraryError::InvalidPreset`] or [`LibraryError::Io`].
    pub fn import_pack(
        &self,
        path: &Path,
        accept_unverified: bool,
        lut_dir: &Path,
    ) -> Result<PackImport, LibraryError> {
        let file = File::open(path).map_err(|err| match err.kind() {
            io::ErrorKind::NotFound => LibraryError::NotFound,
            _ => LibraryError::Io(err),
        })?;
        let mut pack = OpenPack::open(BufReader::new(file), self.pack_keys)?;
        let pack_id = pack.manifest.id.clone();
        if pack.trust == PackTrust::Unverified && !accept_unverified {
            pack.extract(None)?;
            return Ok(PackImport::NeedsConfirmation { pack_id });
        }

        let packs_dir = &self.dirs.packs_dir;
        let staging = Staging::reserve(packs_dir);
        fs::create_dir_all(&staging.0)?;
        let mut presets = pack.extract(Some(&staging.0))?;
        write_synced(&staging.0.join(MANIFEST), &pack.manifest_bytes)?;
        if let Some(signature) = &pack.signature {
            write_synced(&staging.0.join(SIGNATURE), signature)?;
        }

        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;
        let mut taken: HashMap<String, usize> = state
            .entries
            .iter()
            .filter(|e| e.summary.pack_id.as_ref() != Some(&pack_id))
            .map(|e| (e.summary.id.clone(), 0))
            .collect();
        let mut luts = None;
        for preset in &mut presets {
            let lut_file = preset.file.assets.lut.as_ref().map(|lut| lut.file.clone());
            let renamed = taken
                .contains_key(&preset.file.id)
                .then(|| unique_user_id(&preset.bytes, &taken));
            if renamed.is_some() || lut_file.is_some() {
                // Edits the original JSON so that fields from a newer app survive.
                let mut json: Value =
                    serde_json::from_slice(&preset.bytes).map_err(io::Error::other)?;
                if let Some(id) = renamed {
                    json["id"] = id.clone().into();
                    preset.file.id = id;
                }
                if let Some(lut_file) = lut_file {
                    let src = fs::read(staging.0.join(lut_file))?;
                    let luts = match &mut luts {
                        Some(luts) => luts,
                        None => luts.insert(NewLuts::open(lut_dir)?),
                    };
                    luts.import(preset, &src)?;
                    json["params"]["look"]["lut_id"] = preset.file.params["look"]["lut_id"].clone();
                }
                let bytes = serde_json::to_vec_pretty(&json).map_err(io::Error::other)?;
                write_synced(&staging.0.join(&preset.path), &bytes)?;
            }
            taken.insert(preset.file.id.clone(), 0);
        }

        let installed = packs_dir.join(&pack_id);
        let replaced = packs_dir.join(format!("{REPLACED_PREFIX}{pack_id}"));
        let had_previous = installed.exists();
        if had_previous {
            remove_if_present(&replaced)?;
            fs::rename(&installed, &replaced)?;
        }
        if let Err(err) = fs::rename(&staging.0, &installed) {
            if had_previous {
                let _ = fs::rename(&replaced, &installed);
            }
            return Err(err.into());
        }
        if let Some(luts) = &mut luts {
            luts.added.clear();
        }
        let _ = fs::remove_dir_all(&replaced);
        state.reindex_pack(packs_dir, &pack_id, self.pack_keys);
        Ok(PackImport::Installed {
            pack_id,
            imported: presets.len(),
            trust: pack.trust,
        })
    }

    /// Removes an installed pack and returns how many presets went with it. User presets, and LUTs
    /// that edited photos may still use, stay.
    ///
    /// # Errors
    /// [`LibraryError::NotFound`] or [`LibraryError::Io`].
    pub fn uninstall_pack(&self, pack_id: &str) -> Result<usize, LibraryError> {
        if !valid_pack_id(pack_id) {
            return Err(LibraryError::NotFound);
        }
        let packs_dir = &self.dirs.packs_dir;
        let installed = packs_dir.join(pack_id);
        let mut guard = self.lock_ready();
        let state = guard.as_mut().ok_or(LibraryError::NotFound)?;
        if !fs::symlink_metadata(&installed).is_ok_and(|meta| meta.is_dir()) {
            return Err(LibraryError::NotFound);
        }
        // Otherwise `recover` would bring the pack back.
        remove_if_present(&packs_dir.join(format!("{REPLACED_PREFIX}{pack_id}")))?;
        let trash = Staging::reserve(packs_dir);
        fs::rename(&installed, &trash.0)?;
        let before = state.entries.len();
        state.reindex_pack(packs_dir, pack_id, self.pack_keys);
        Ok(before - state.entries.len())
    }

    /// Writes presets to a new unsigned pack `dir/file_name`. User LUTs are embedded only when
    /// `luts` is given, which means that the user agreed (REQ-L01-20). Returns the ids that
    /// deserve the missing-skin-protection warning (REQ-L01-10).
    ///
    /// # Errors
    /// [`LibraryError::InvalidArg`], [`LibraryError::NotFound`] for a missing preset or LUT,
    /// [`LibraryError::ReadOnly`] for a preset from a newer app, or [`LibraryError::Io`],
    /// also when the destination exists.
    pub fn export_pack(
        &self,
        preset_ids: &[String],
        luts: Option<&LutLibrary>,
        dir: &Path,
        file_name: &str,
    ) -> Result<Vec<String>, LibraryError> {
        let bad_ids = || LibraryError::InvalidArg { path: "presetIds" };
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut unprotected = Vec::new();
        for id in preset_ids {
            let loaded = self.get(id)?;
            if loaded.report.readonly_newer {
                return Err(LibraryError::ReadOnly);
            }
            let mut preset = loaded.file;
            preset.thumbnail = None;
            preset.assets.lut = None;
            let lut_id = preset
                .params
                .pointer("/look/lut_id")
                .and_then(Value::as_str)
                .filter(|lut_id| lut_id.starts_with("u_"));
            if let (Some(luts), Some(lut_id)) = (luts, lut_id) {
                let (asset, cube) = embed_lut(luts, lut_id)?;
                files.insert(asset.file.clone(), cube);
                preset.assets.lut = Some(asset);
            }
            if needs_pack_skin_protect_warning(&preset) {
                unprotected.push(id.clone());
            }
            let mut json = serde_json::to_value(&preset).map_err(io::Error::other)?;
            json.sort_all_objects();
            let bytes = serde_json::to_vec(&json).map_err(io::Error::other)?;
            let path = format!("presets/{}{PRESET_SUFFIX}", preset.id);
            if files.insert(path, bytes).is_some() {
                return Err(bad_ids());
            }
        }
        let total: u64 = files.values().map(|bytes| bytes.len() as u64).sum();
        // `>=` leaves one entry for the manifest.
        if preset_ids.is_empty()
            || files.len() >= PACK_MAX_ENTRIES
            || total > PACK_MAX_UNCOMPRESSED - MAX_MANIFEST_BYTES
        {
            return Err(bad_ids());
        }

        let listed: Vec<PackFile> = files
            .iter()
            .map(|(path, bytes)| PackFile {
                path: path.clone(),
                sha256: hex(&Sha256::digest(bytes)),
                bytes: bytes.len() as u64,
            })
            .collect();
        // The id follows the content, so installing a pack never replaces somebody else's.
        let seed = serde_json::to_vec(&listed).map_err(io::Error::other)?;
        let stem = file_name
            .rsplit_once('.')
            .map_or(file_name, |(stem, _)| stem);
        let manifest = PackManifest {
            pack_schema_version: PACK_SCHEMA_VERSION,
            id: format!("p_{}", &blake3::hash(&seed).to_hex()[..16]),
            version: "1.0.0".to_owned(),
            name: PresetName::Text {
                vi: stem.chars().take(80).collect(),
                en: None,
            },
            files: listed,
            min_app_version: None,
        };
        let manifest = serde_json::to_vec_pretty(&manifest).map_err(io::Error::other)?;

        let mut zip = ZipWriter::new(AtomicFile::create(dir, file_name)?);
        // Uncompressed: a flat LUT would deflate past `PACK_MAX_RATIO` and be refused on import.
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let entries = files.iter().map(|(path, bytes)| (path.as_str(), bytes));
        for (path, bytes) in std::iter::once((MANIFEST, &manifest)).chain(entries) {
            zip.start_file(path, options).map_err(io::Error::other)?;
            zip.write_all(bytes)?;
        }
        zip.finish().map_err(io::Error::other)?.commit(false)?;
        Ok(unprotected)
    }
}

/// `.cube` text and asset entry of a LUT in the user's library.
fn embed_lut(luts: &LutLibrary, lut_id: &str) -> Result<(AssetRef, Vec<u8>), LibraryError> {
    // Only an id from the index becomes a path.
    let record = luts
        .list()
        .map_err(lut_library_error)?
        .into_iter()
        .find(|record| record["id"] == lut_id)
        .ok_or(LibraryError::NotFound)?;
    let record: LutRecord = serde_json::from_value(record).map_err(io::Error::other)?;
    let (lut, space) = lutbin::decode(&luts.read_lutbin(lut_id)?).map_err(io::Error::other)?;
    let cube = cube::write(&lut).into_bytes();
    let space = serde_json::to_value(space).map_err(io::Error::other)?;
    let asset = AssetRef {
        file: format!("assets/luts/{lut_id}.cube"),
        sha256: hex(&Sha256::digest(&cube)),
        input_space: space.as_str().map(str::to_owned),
        license: record
            .license_note
            .filter(|note| (2..=64).contains(&note.chars().count()))
            .unwrap_or_else(|| "LicenseRef-User".to_owned()),
    };
    Ok((asset, cube))
}
