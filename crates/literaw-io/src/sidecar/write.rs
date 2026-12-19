//! Atomic sidecar writes, `.bak` creation, and orphan temp cleanup
//! (REQ-P13-09, REQ-P13-10, REQ-P13-25).

use std::borrow::Cow;
use std::collections::hash_map::RandomState;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::hash::BuildHasher;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use super::SidecarError;

/// Sidecar filename suffix appended verbatim to the source image filename.
pub const SIDECAR_SUFFIX: &str = ".literaw.json";

/// Minimum age before an orphaned temporary file is removed by [`sweep_temp`].
pub const ORPHAN_TMP_AGE: Duration = Duration::from_hours(24);

const TMP_PREFIX: &str = ".~";
const TMP_SUFFIX: &str = ".tmp";
const TMP_MARKER: &str = ".literaw.json.";
const BAK_SUFFIX: &str = ".bak";
const TMP_CREATE_ATTEMPTS: u32 = 16;

#[cfg(any(windows, test))]
const WINDOWS_LONG_PATH_THRESHOLD: usize = 240;

#[cfg(debug_assertions)]
const FAULT_EXIT_CODE: i32 = 99;

/// Result of a successful sidecar write.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WriteReport {
    /// `false` if content was unchanged (always `true` for [`write_atomic`]).
    pub wrote: bool,
    /// `true` when an existing target was backed up to `<target>.bak`.
    pub made_bak: bool,
    /// Elapsed wall-clock time in milliseconds.
    pub ms: f32,
    /// `true` when written to the fallback directory (always `false` for [`write_atomic`]).
    pub fallback: bool,
}

/// Returns the sidecar path for `image` by appending [`SIDECAR_SUFFIX`] verbatim
/// without Unicode normalization (REQ-P13-25).
#[must_use]
pub fn sidecar_path(image: &Path) -> PathBuf {
    append_suffix(image, SIDECAR_SUFFIX)
}

/// Returns the backup path `<sidecar>.bak` by appending `.bak` verbatim.
#[must_use]
pub fn backup_path(sidecar: &Path) -> PathBuf {
    append_suffix(sidecar, BAK_SUFFIX)
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut out = OsString::with_capacity(path.as_os_str().len() + suffix.len());
    out.push(path.as_os_str());
    out.push(suffix);
    PathBuf::from(out)
}

/// Atomically writes `bytes` to `target` via a hidden sibling temp file, fsync, and replace.
///
/// When `make_bak` is `true` and `target` already exists, its previous contents are first
/// written atomically to `<target>.bak` (overwriting any prior backup).
///
/// # Errors
/// Returns [`SidecarError::Write`] if `target` has no filename or any filesystem call fails.
pub fn write_atomic(
    target: &Path,
    bytes: &[u8],
    make_bak: bool,
) -> Result<WriteReport, SidecarError> {
    if target.file_name().is_none() {
        return Err(SidecarError::Write(ErrorKind::InvalidInput));
    }

    let start = Instant::now();
    let mut backed_up = false;

    if make_bak {
        let fs_target = prepare_fs_path(target);
        match fs::read(&*fs_target) {
            Ok(old_bytes) => {
                write_bytes_atomic(&backup_path(target), &old_bytes, false)?;
                backed_up = true;
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(SidecarError::Write(err.kind())),
        }
    }

    write_bytes_atomic(target, bytes, true)?;

    Ok(WriteReport {
        wrote: true,
        made_bak: backed_up,
        ms: start.elapsed().as_secs_f32() * 1000.0,
        fallback: false,
    })
}

fn write_bytes_atomic(
    target: &Path,
    bytes: &[u8],
    inject_faults: bool,
) -> Result<(), SidecarError> {
    let (tmp_path, file) = create_temp_file(target).map_err(|e| SidecarError::Write(e.kind()))?;
    let mut replaced = false;
    let res = finish_write(file, bytes, &tmp_path, target, inject_faults, &mut replaced);
    if !replaced && res.is_err() {
        let _ = fs::remove_file(prepare_fs_path(&tmp_path));
    }
    res.map_err(|e| SidecarError::Write(e.kind()))
}

fn finish_write(
    mut file: File,
    bytes: &[u8],
    tmp_path: &Path,
    target: &Path,
    inject_faults: bool,
    replaced: &mut bool,
) -> io::Result<()> {
    if inject_faults {
        maybe_fault("before_write_tmp");
    }

    if inject_faults && fault_point_is("mid_write") {
        let mid = bytes.len() / 2;
        file.write_all(&bytes[..mid])?;
        file.flush()?;
        maybe_fault("mid_write");
        file.write_all(&bytes[mid..])?;
    } else {
        file.write_all(bytes)?;
    }

    file.flush()?;
    if inject_faults {
        maybe_fault("after_write_before_fsync");
    }

    file.sync_all()?;
    drop(file);
    if inject_faults {
        maybe_fault("after_fsync_before_rename");
    }

    replace_file(tmp_path, target)?;
    *replaced = true;
    if inject_faults {
        maybe_fault("after_rename");
    }

    sync_parent_dir(target)
}

fn create_temp_file(target: &Path) -> io::Result<(PathBuf, File)> {
    let dir = target.parent().unwrap_or_else(|| Path::new(""));
    let file_name = target
        .file_name()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "missing file name"))?;
    let pid = std::process::id();

    for _ in 0..TMP_CREATE_ATTEMPTS {
        let rand = next_random_u64();
        let mut name = OsString::from(TMP_PREFIX);
        name.push(file_name);
        name.push(format!(".{pid}.{rand:016x}{TMP_SUFFIX}"));
        let tmp = if dir.as_os_str().is_empty() {
            PathBuf::from(name)
        } else {
            dir.join(name)
        };
        let fs_tmp = prepare_fs_path(&tmp);
        match open_hidden_temp(&fs_tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
    }

    Err(io::Error::new(
        ErrorKind::AlreadyExists,
        "failed to allocate unique temp file",
    ))
}

fn next_random_u64() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    RandomState::new().hash_one(seq)
}

#[cfg(not(windows))]
fn open_hidden_temp(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

#[cfg(windows)]
fn open_hidden_temp(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN;

    OpenOptions::new()
        .write(true)
        .create_new(true)
        .attributes(FILE_ATTRIBUTE_HIDDEN)
        .open(path)
}

#[cfg(not(windows))]
fn replace_file(src: &Path, dst: &Path) -> io::Result<()> {
    fs::rename(src, dst)
}

#[cfg(windows)]
fn replace_file(src: &Path, dst: &Path) -> io::Result<()> {
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const RENAME_RETRIES: u32 = 5;
    const RENAME_RETRY_DELAY: Duration = Duration::from_millis(50);

    let fs_src = prepare_fs_path(src);
    let fs_dst = prepare_fs_path(dst);
    for attempt in 0..=RENAME_RETRIES {
        match move_file_replace_write_through(&fs_src, &fs_dst) {
            Ok(()) => return Ok(()),
            Err(err)
                if attempt < RENAME_RETRIES
                    && matches!(
                        err.raw_os_error(),
                        Some(ERROR_SHARING_VIOLATION | ERROR_ACCESS_DENIED)
                    ) =>
            {
                std::thread::sleep(RENAME_RETRY_DELAY);
            }
            Err(err) => return Err(err),
        }
    }
    unreachable!("loop always returns on the final attempt")
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn move_file_replace_write_through(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    let src_w: Vec<u16> = src.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst_w: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `src_w` and `dst_w` are valid NUL-terminated UTF-16 buffers that stay
    // alive and immutable for the entire synchronous `MoveFileExW` call.
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(unix)]
fn sync_parent_dir(target: &Path) -> io::Result<()> {
    let dir = match target.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_parent_dir(_target: &Path) -> io::Result<()> {
    // On Windows, `MOVEFILE_WRITE_THROUGH` flushes the rename metadata.
    Ok(())
}

/// Removes orphaned sidecar temp files in `dir` older than [`ORPHAN_TMP_AGE`].
///
/// Only regular files matching `.~*.literaw.json.*.tmp` (including `.bak` temp files) are
/// removed; directories, symlinks, newer files, and unrelated `.tmp` files are skipped.
/// Returns the number of files successfully removed, or `0` if `dir` cannot be read.
#[must_use]
pub fn sweep_temp(dir: &Path) -> usize {
    let fs_dir = prepare_fs_path(dir);
    let Ok(entries) = fs::read_dir(&*fs_dir) else {
        return 0;
    };
    let now = SystemTime::now();
    let mut removed = 0;

    for entry in entries.flatten() {
        if !is_orphan_temp_name(&entry.file_name()) {
            continue;
        }
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if !now
            .duration_since(modified)
            .is_ok_and(|age| age > ORPHAN_TMP_AGE)
        {
            continue;
        }
        let path = entry.path();
        if fs::remove_file(prepare_fs_path(&path)).is_ok() {
            removed += 1;
        }
    }

    removed
}

fn is_orphan_temp_name(name: &OsStr) -> bool {
    let s = name.to_string_lossy();
    s.starts_with(TMP_PREFIX) && s.ends_with(TMP_SUFFIX) && s.contains(TMP_MARKER)
}

#[cfg(not(windows))]
fn prepare_fs_path(path: &Path) -> Cow<'_, Path> {
    Cow::Borrowed(path)
}

#[cfg(windows)]
fn prepare_fs_path(path: &Path) -> Cow<'_, Path> {
    match path.to_str() {
        Some(s) => match format_windows_extended_path(s) {
            Cow::Borrowed(_) => Cow::Borrowed(path),
            Cow::Owned(owned) => Cow::Owned(PathBuf::from(owned)),
        },
        None => Cow::Borrowed(path),
    }
}

#[cfg(any(windows, test))]
fn format_windows_extended_path(path: &str) -> Cow<'_, str> {
    if path.encode_utf16().count() <= WINDOWS_LONG_PATH_THRESHOLD
        || path.starts_with(r"\\?\")
        || path.starts_with(r"\\.\")
    {
        return Cow::Borrowed(path);
    }

    let normalized = path.replace('/', r"\");
    if let Some(unc_tail) = normalized.strip_prefix(r"\\") {
        Cow::Owned(format!(r"\\?\UNC\{unc_tail}"))
    } else if is_windows_drive_path(&normalized) {
        Cow::Owned(format!(r"\\?\{normalized}"))
    } else {
        Cow::Borrowed(path)
    }
}

#[cfg(any(windows, test))]
fn is_windows_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\'
}

#[cfg(debug_assertions)]
fn active_fault_point() -> Option<&'static str> {
    static POINT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    POINT
        .get_or_init(|| std::env::var("LITERAW_FAULT_POINT").ok())
        .as_deref()
}

#[cfg(debug_assertions)]
fn fault_point_is(name: &str) -> bool {
    active_fault_point() == Some(name)
}

#[cfg(not(debug_assertions))]
const fn fault_point_is(_name: &str) -> bool {
    false
}

#[cfg(debug_assertions)]
fn maybe_fault(name: &str) {
    if fault_point_is(name) {
        std::process::exit(FAULT_EXIT_CODE);
    }
}

#[cfg(not(debug_assertions))]
const fn maybe_fault(_name: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-SIDE-006: Windows extended-length and UNC path formatting for > 240 UTF-16 units.
    #[test]
    fn windows_extended_path_formatting() {
        let short = r"D:\Ảnh cưới\IMG_0001.RAF.literaw.json";
        assert_eq!(format_windows_extended_path(short), short);

        let segment = "thu-muc-rat-dai-".repeat(20);
        let long_drive = format!(r"D:\{segment}\IMG.RAF.literaw.json");
        assert_eq!(
            format_windows_extended_path(&long_drive),
            format!(r"\\?\{long_drive}")
        );

        let long_slash = format!("D:/{segment}/IMG.RAF.literaw.json");
        assert_eq!(
            format_windows_extended_path(&long_slash),
            format!(r"\\?\D:\{segment}\IMG.RAF.literaw.json")
        );

        let long_unc = format!(r"\\nas\photos\{segment}\IMG.RAF.literaw.json");
        assert_eq!(
            format_windows_extended_path(&long_unc),
            format!(r"\\?\UNC\nas\photos\{segment}\IMG.RAF.literaw.json")
        );

        let already = format!(r"\\?\D:\{segment}\IMG.RAF.literaw.json");
        assert_eq!(format_windows_extended_path(&already), already);

        let relative = format!(r"relative\{segment}\IMG.RAF.literaw.json");
        assert_eq!(format_windows_extended_path(&relative), relative);
    }
}
