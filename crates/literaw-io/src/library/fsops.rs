//! Safe library file operations (SPEC-U02 REQ-U02-19, REQ-U02-20, AC-U02-16):
//! trash + restore, non-overwriting rename with rollback, and same/cross-device move,
//! always keeping `<image>.literaw.json` and `.bak` bundled with the image.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::path_norm::normalize;
use crate::sidecar::{backup_path, sidecar_path};

/// Tolerance (seconds) when matching `TrashItem::time_deleted` against the pre-delete timestamp,
/// accounting for 1-second timestamp granularity in Trash backends.
const TRASH_TIME_SKEW_SECS: i64 = 2;

/// Errors from safe library file operations. Messages never include file paths (REQ-U02-26).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FsOpError {
    #[error("source file or directory not found")]
    NotFound,
    #[error("destination already exists")]
    Exists,
    #[error("invalid file name")]
    InvalidName,
    #[error("destination is not a directory")]
    InvalidDestination,
    #[error("trash is not available for this location")]
    TrashUnavailable,
    #[error("copied file verification failed")]
    VerifyFailed,
    #[error("filesystem error: {0}")]
    Io(io::ErrorKind),
    #[error("trash operation failed")]
    Trash,
}

impl From<io::Error> for FsOpError {
    fn from(err: io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::AlreadyExists => Self::Exists,
            kind => Self::Io(kind),
        }
    }
}

impl From<trash::Error> for FsOpError {
    fn from(err: trash::Error) -> Self {
        match err {
            trash::Error::RestoreCollision { .. } => Self::Exists,
            trash::Error::CouldNotAccess { .. } => Self::NotFound,
            _ => Self::Trash,
        }
    }
}

/// Receipt recorded when moving images to Trash, used to restore them in-session (REQ-U02-19).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashReceipt {
    paths: Vec<PathBuf>,
    deleted_since: i64,
}

impl TrashReceipt {
    /// Canonicalized original paths of all files (images + sidecars + `.bak`) that were trashed.
    #[must_use]
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }
}

/// Returns the existing files belonging to `image`:
/// `[image, <image>.literaw.json, <image>.literaw.json.bak]`.
///
/// # Errors
/// [`FsOpError::NotFound`] if `image` does not exist.
pub fn image_bundle(image: &Path) -> Result<Vec<PathBuf>, FsOpError> {
    if !path_exists(image) {
        return Err(FsOpError::NotFound);
    }
    let mut files = Vec::with_capacity(3);
    files.push(image.to_path_buf());
    let sc = sidecar_path(image);
    if path_exists(&sc) {
        files.push(sc.clone());
    }
    let bak = backup_path(&sc);
    if path_exists(&bak) {
        files.push(bak);
    }
    Ok(files)
}

/// Moves `images` and their existing sidecar + `.bak` files to the OS Trash / Recycle Bin
/// in a single operation (REQ-U02-19). Never permanently deletes.
///
/// # Errors
/// - [`FsOpError::NotFound`] if any image does not exist.
/// - [`FsOpError::TrashUnavailable`] for UNC network paths or locations without a Trash.
/// - [`FsOpError::Trash`] if the OS trash operation fails.
pub fn trash_images<P: AsRef<Path>>(images: &[P]) -> Result<TrashReceipt, FsOpError> {
    let mut bundle_paths = Vec::with_capacity(images.len() * 3);
    for img in images {
        let img = img.as_ref();
        if is_unc_path(img) {
            return Err(FsOpError::TrashUnavailable);
        }
        bundle_paths.extend(image_bundle(img)?);
    }
    if bundle_paths.is_empty() {
        return Ok(TrashReceipt {
            paths: Vec::new(),
            deleted_since: now_unix_secs(),
        });
    }

    let mut canonical = Vec::with_capacity(bundle_paths.len());
    for p in &bundle_paths {
        canonical.push(canonicalize_parent(p)?);
    }

    let deleted_since = now_unix_secs().saturating_sub(TRASH_TIME_SKEW_SECS);
    trash::delete_all(&bundle_paths)?;
    Ok(TrashReceipt {
        paths: canonical,
        deleted_since,
    })
}

/// Restores all files recorded in `receipt` from the OS Trash / Recycle Bin (REQ-U02-19).
///
/// # Errors
/// - [`FsOpError::NotFound`] if any trashed file is no longer in the Trash.
/// - [`FsOpError::Exists`] if a file already exists at any original path.
/// - [`FsOpError::Trash`] if listing or restoring from Trash fails.
pub fn restore_trashed(receipt: &TrashReceipt) -> Result<usize, FsOpError> {
    if receipt.paths.is_empty() {
        return Ok(0);
    }
    for p in &receipt.paths {
        if path_exists(p) {
            return Err(FsOpError::Exists);
        }
    }

    let items = trash::os_limited::list()?;
    // Index the most recently deleted TrashItem for each normalized original path.
    let mut by_norm: HashMap<String, trash::TrashItem> = HashMap::new();
    for item in items {
        if item.time_deleted < receipt.deleted_since {
            continue;
        }
        let key = normalize(&item.original_path());
        match by_norm.get(&key) {
            Some(prev) if prev.time_deleted >= item.time_deleted => {}
            _ => {
                by_norm.insert(key, item);
            }
        }
    }

    let mut to_restore = Vec::with_capacity(receipt.paths.len());
    for expected in &receipt.paths {
        let key = normalize(expected);
        let item = by_norm.remove(&key).ok_or(FsOpError::NotFound)?;
        to_restore.push(item);
    }

    let count = to_restore.len();
    trash::os_limited::restore_all(to_restore)?;
    Ok(count)
}

/// Renames `image` within its parent directory to `new_name`, moving any existing
/// `<image>.literaw.json` and `.bak` alongside it (REQ-U02-20).
/// Refuses to overwrite any existing destination file and rolls back on mid-operation failure.
///
/// # Errors
/// - [`FsOpError::InvalidName`] if `new_name` is empty, `.`, `..`, or contains path separators.
/// - [`FsOpError::NotFound`] if `image` does not exist.
/// - [`FsOpError::Exists`] if any destination path already exists.
/// - [`FsOpError::Io`] on filesystem failure (after rolling back already-renamed files).
pub fn rename_image(image: &Path, new_name: impl AsRef<OsStr>) -> Result<PathBuf, FsOpError> {
    let new_name = new_name.as_ref();
    validate_filename(new_name)?;
    let parent = image.parent().ok_or(FsOpError::InvalidName)?;
    let dest = parent.join(new_name);
    let pairs = build_move_pairs(image, &dest)?;
    rename_pairs_with(&pairs, |src, dst| fs::rename(src, dst))?;
    Ok(dest)
}

/// Moves `image` and its existing sidecar + `.bak` into `dest_dir` (REQ-U02-20).
/// Refuses to overwrite existing files. On cross-device moves (`CrossesDevices`),
/// copies each file, verifies integrity, and moves the source bundle to Trash.
///
/// # Errors
/// - [`FsOpError::InvalidDestination`] if `dest_dir` is not an existing directory.
/// - [`FsOpError::NotFound`] if `image` does not exist.
/// - [`FsOpError::Exists`] if any destination path already exists.
/// - [`FsOpError::TrashUnavailable`] / [`FsOpError::Trash`] if cross-device source trashing fails.
/// - [`FsOpError::VerifyFailed`] / [`FsOpError::Io`] on copy or rename failure.
pub fn move_image(image: &Path, dest_dir: &Path) -> Result<PathBuf, FsOpError> {
    move_image_with(
        image,
        dest_dir,
        |src, dst| fs::rename(src, dst),
        copy_and_verify,
        |sources| {
            for s in sources {
                if is_unc_path(s) {
                    return Err(FsOpError::TrashUnavailable);
                }
            }
            trash::delete_all(sources).map_err(FsOpError::from)
        },
    )
}

fn move_image_with<FRename, FCopy, FTrash>(
    image: &Path,
    dest_dir: &Path,
    mut rename_fn: FRename,
    mut copy_fn: FCopy,
    mut trash_fn: FTrash,
) -> Result<PathBuf, FsOpError>
where
    FRename: FnMut(&Path, &Path) -> io::Result<()>,
    FCopy: FnMut(&Path, &Path) -> Result<(), FsOpError>,
    FTrash: FnMut(&[PathBuf]) -> Result<(), FsOpError>,
{
    if !dest_dir.is_dir() {
        return Err(FsOpError::InvalidDestination);
    }
    let file_name = image.file_name().ok_or(FsOpError::InvalidName)?;
    let dest = dest_dir.join(file_name);
    let pairs = build_move_pairs(image, &dest)?;

    match rename_pairs_with(&pairs, &mut rename_fn) {
        Ok(()) => Ok(dest),
        Err(FsOpError::Io(io::ErrorKind::CrossesDevices)) => {
            cross_device_move(&pairs, &mut copy_fn, &mut trash_fn)?;
            Ok(dest)
        }
        Err(err) => Err(err),
    }
}

fn build_move_pairs(image: &Path, dest: &Path) -> Result<Vec<(PathBuf, PathBuf)>, FsOpError> {
    if !path_exists(image) {
        return Err(FsOpError::NotFound);
    }

    let src_sc = sidecar_path(image);
    let dst_sc = sidecar_path(dest);
    let src_bak = backup_path(&src_sc);
    let dst_bak = backup_path(&dst_sc);

    let mut pairs = Vec::with_capacity(3);
    pairs.push((image.to_path_buf(), dest.to_path_buf()));
    if path_exists(&src_sc) {
        pairs.push((src_sc, dst_sc));
    }
    if path_exists(&src_bak) {
        pairs.push((src_bak, dst_bak));
    }

    // Refuse if ANY destination path already exists (never overwrite — REQ-U02-20).
    for (_, dst) in &pairs {
        if path_exists(dst) {
            return Err(FsOpError::Exists);
        }
    }
    Ok(pairs)
}

fn rename_pairs_with<F>(pairs: &[(PathBuf, PathBuf)], mut rename_fn: F) -> Result<(), FsOpError>
where
    F: FnMut(&Path, &Path) -> io::Result<()>,
{
    let mut done: Vec<(&Path, &Path)> = Vec::with_capacity(pairs.len());
    for (src, dst) in pairs {
        if let Err(err) = rename_fn(src, dst) {
            // Roll back already-renamed files in reverse order.
            for (prev_src, prev_dst) in done.into_iter().rev() {
                if let Err(rb_err) = rename_fn(prev_dst, prev_src) {
                    tracing::warn!(kind = ?rb_err.kind(), "rollback rename failed");
                }
            }
            return Err(FsOpError::from(err));
        }
        done.push((src.as_path(), dst.as_path()));
    }
    Ok(())
}

fn cross_device_move<FCopy, FTrash>(
    pairs: &[(PathBuf, PathBuf)],
    copy_fn: &mut FCopy,
    trash_fn: &mut FTrash,
) -> Result<(), FsOpError>
where
    FCopy: FnMut(&Path, &Path) -> Result<(), FsOpError>,
    FTrash: FnMut(&[PathBuf]) -> Result<(), FsOpError>,
{
    let mut created: Vec<&Path> = Vec::with_capacity(pairs.len());
    for (src, dst) in pairs {
        if let Err(err) = copy_fn(src, dst) {
            cleanup_created(&created);
            return Err(err);
        }
        created.push(dst.as_path());
    }

    let sources: Vec<PathBuf> = pairs.iter().map(|(src, _)| src.clone()).collect();
    if let Err(err) = trash_fn(&sources) {
        cleanup_created(&created);
        return Err(err);
    }
    Ok(())
}

fn cleanup_created(created: &[&Path]) {
    for dst in created.iter().rev() {
        let _ = fs::remove_file(dst);
    }
}

/// Copies `src` to a brand-new file at `dst` (`create_new`), flushes to disk, and verifies size.
fn copy_and_verify(src: &Path, dst: &Path) -> Result<(), FsOpError> {
    let expected_len = fs::metadata(src)?.len();
    let mut reader = File::open(src)?;
    let mut writer = OpenOptions::new().write(true).create_new(true).open(dst)?;
    let copied = match io::copy(&mut reader, &mut writer) {
        Ok(n) => n,
        Err(err) => {
            drop(writer);
            let _ = fs::remove_file(dst);
            return Err(FsOpError::from(err));
        }
    };
    if let Err(err) = writer.sync_all() {
        drop(writer);
        let _ = fs::remove_file(dst);
        return Err(FsOpError::from(err));
    }
    drop(writer);

    let actual_len = fs::metadata(dst).map_or(0, |m| m.len());
    if copied != expected_len || actual_len != expected_len {
        let _ = fs::remove_file(dst);
        return Err(FsOpError::VerifyFailed);
    }
    Ok(())
}

fn validate_filename(name: &OsStr) -> Result<(), FsOpError> {
    if name.is_empty() {
        return Err(FsOpError::InvalidName);
    }
    let text = name.to_string_lossy();
    if text.contains(['/', '\\', '\0', ':']) {
        return Err(FsOpError::InvalidName);
    }
    let mut comps = Path::new(name).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(FsOpError::InvalidName),
    }
}

fn path_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn is_unc_path(path: &Path) -> bool {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.len() >= 4 && rest[..4].eq_ignore_ascii_case(r"UNC\")
    } else {
        text.starts_with(r"\\") && !text.starts_with(r"\\.\")
    }
}

fn canonicalize_parent(path: &Path) -> Result<PathBuf, FsOpError> {
    let abs = if path.is_relative() {
        std::env::current_dir()?.join(path)
    } else {
        path.to_path_buf()
    };
    let parent = abs.parent().ok_or(FsOpError::InvalidName)?;
    let name = abs.file_name().ok_or(FsOpError::InvalidName)?;
    let canon_parent = parent.canonicalize()?;
    Ok(canon_parent.join(name))
}

fn now_unix_secs() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    i64::try_from(secs).unwrap_or(i64::MAX)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("literaw_fsops_unit")
            .join(format!("{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    // TC-INT-LIB-005: mid-bundle rename failure rolls back already-renamed image.
    #[test]
    fn rename_rolls_back_on_sidecar_failure() {
        let dir = tmp("rollback");
        let img = dir.join("IMG_1.RAF");
        let sc = sidecar_path(&img);
        fs::write(&img, b"RAW").unwrap();
        fs::write(&sc, b"SC").unwrap();

        let dest = dir.join("IMG_2.RAF");
        let pairs = build_move_pairs(&img, &dest).unwrap();
        let mut calls = 0usize;
        let err = rename_pairs_with(&pairs, |src, dst| {
            calls += 1;
            if calls == 2 {
                // Fail when renaming sidecar (second pair).
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "injected"));
            }
            fs::rename(src, dst)
        })
        .unwrap_err();

        assert_eq!(err, FsOpError::Io(io::ErrorKind::PermissionDenied));
        // Image must be rolled back to original name; destination must not exist.
        assert!(img.exists());
        assert!(sc.exists());
        assert!(!dest.exists());
        assert!(!sidecar_path(&dest).exists());
        assert_eq!(fs::read(&img).unwrap(), b"RAW");
        assert_eq!(fs::read(&sc).unwrap(), b"SC");
    }

    // TC-INT-LIB-005, TC-INT-IO-003: cross-device move copies, verifies, and trashes sources.
    #[test]
    fn cross_device_move_copies_verifies_and_trashes_source() {
        let root = tmp("cross_dev_ok");
        let src_dir = root.join("src");
        let dst_dir = root.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let img = src_dir.join("IMG_X.RAF");
        let sc = sidecar_path(&img);
        fs::write(&img, b"RAW-PAYLOAD-42").unwrap();
        fs::write(&sc, b"SIDECAR-42").unwrap();
        let hash_before = blake3::hash(&fs::read(&img).unwrap());

        let mut trashed: Vec<PathBuf> = Vec::new();
        let moved = move_image_with(
            &img,
            &dst_dir,
            |_, _| Err(io::Error::from(io::ErrorKind::CrossesDevices)),
            copy_and_verify,
            |sources| {
                trashed.extend_from_slice(sources);
                for s in sources {
                    fs::remove_file(s).unwrap();
                }
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(moved, dst_dir.join("IMG_X.RAF"));
        assert_eq!(trashed, vec![img.clone(), sc.clone()]);
        assert_eq!(blake3::hash(&fs::read(&moved).unwrap()), hash_before);
        assert_eq!(fs::read(sidecar_path(&moved)).unwrap(), b"SIDECAR-42");
    }

    // TC-INT-LIB-005: if verification or trashing fails during cross-device move, copies are cleaned up and sources stay untouched.
    #[test]
    fn cross_device_move_cleans_up_on_trash_failure() {
        let root = tmp("cross_dev_fail");
        let src_dir = root.join("src");
        let dst_dir = root.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let img = src_dir.join("IMG_Y.RAF");
        let sc = sidecar_path(&img);
        fs::write(&img, b"RAW-Y").unwrap();
        fs::write(&sc, b"SC-Y").unwrap();

        let err = move_image_with(
            &img,
            &dst_dir,
            |_, _| Err(io::Error::from(io::ErrorKind::CrossesDevices)),
            copy_and_verify,
            |_| Err(FsOpError::TrashUnavailable),
        )
        .unwrap_err();

        assert_eq!(err, FsOpError::TrashUnavailable);
        assert!(img.exists());
        assert!(sc.exists());
        assert!(!dst_dir.join("IMG_Y.RAF").exists());
        assert!(!sidecar_path(&dst_dir.join("IMG_Y.RAF")).exists());
    }
}
