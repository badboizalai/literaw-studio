//! Streaming atomic output file for exports (REQ-P12-03, REQ-P12-04): a hidden sibling temp
//! file, flushed to disk, then renamed to the final name.
//!
//! A writer holds a lock on its temp file until the rename is done, so an unlocked temp file
//! belongs to a job that has ended.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const TMP_SUFFIX: &str = ".literaw-tmp";
/// Age at which a temp file counts as orphaned where locks are unsupported.
const ORPHAN_AGE: Duration = Duration::from_hours(24);

/// An export file being written. Dropping it without [`Self::commit`] removes the temp file.
#[derive(Debug)]
pub struct AtomicFile {
    file: File,
    tmp: PathBuf,
    dest: PathBuf,
    committed: bool,
}

impl AtomicFile {
    /// Creates `dir/.<final_name>.literaw-tmp`, replacing an orphan of the same name.
    ///
    /// # Errors
    /// `InvalidInput` if `final_name` is not a plain file name, `AlreadyExists` if another
    /// writer is using the temp file, or the filesystem error (`StorageFull`,
    /// `PermissionDenied`, …).
    pub fn create(dir: &Path, final_name: &str) -> io::Result<Self> {
        if Path::new(final_name).file_name() != Some(OsStr::new(final_name)) {
            return Err(ErrorKind::InvalidInput.into());
        }
        let tmp = dir.join(format!(".{final_name}{TMP_SUFFIX}"));
        let file = match create_hidden(&tmp) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists && remove_if_orphan(&tmp) => {
                create_hidden(&tmp)?
            }
            other => other?,
        };
        // shortcut: another writer of the same name could claim the file between create and
        // lock; make create+lock exclusive if two jobs ever share a destination.
        if let Err(TryLockError::WouldBlock) = file.try_lock() {
            return Err(ErrorKind::AlreadyExists.into());
        }
        Ok(Self {
            file,
            tmp,
            dest: dir.join(final_name),
            committed: false,
        })
    }

    /// Flushes to disk and renames to the final name, which is returned.
    ///
    /// # Errors
    /// `AlreadyExists` if the final name is taken and `allow_replace` is false, or the
    /// filesystem error. The temp file is removed in both cases.
    pub fn commit(mut self, allow_replace: bool) -> io::Result<PathBuf> {
        self.file.sync_all()?;
        rename(&self.tmp, &self.dest, allow_replace)?;
        self.committed = true;
        Ok(std::mem::take(&mut self.dest))
    }
}

impl Write for AtomicFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Seek for AtomicFile {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.file.seek(pos)
    }
}

impl Drop for AtomicFile {
    fn drop(&mut self) {
        if !self.committed {
            // Best effort: a leftover is picked up by `sweep_temp`.
            let _ = fs::remove_file(&self.tmp);
        }
    }
}

/// Opens a source image or sidecar; exporting never writes to them (REQ-P12-04).
///
/// # Errors
/// The filesystem error.
pub fn open_source(path: &Path) -> io::Result<File> {
    File::open(path)
}

/// Removes orphaned export temp files in `dir` and returns how many were removed.
#[must_use]
pub fn sweep_temp(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with('.')
                && name.ends_with(TMP_SUFFIX)
                && e.file_type().is_ok_and(|t| t.is_file())
                && remove_if_orphan(&e.path())
        })
        .count()
}

fn remove_if_orphan(tmp: &Path) -> bool {
    let Ok(file) = File::open(tmp) else {
        return false;
    };
    let orphan = match file.try_lock() {
        Ok(()) => true,
        Err(TryLockError::WouldBlock) => false,
        Err(TryLockError::Error(_)) => file
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > ORPHAN_AGE)),
    };
    orphan && fs::remove_file(tmp).is_ok()
}

fn create_hidden(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.attributes(windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN);
    }
    options.open(path)
}

#[cfg(not(windows))]
fn rename(src: &Path, dst: &Path, allow_replace: bool) -> io::Result<()> {
    if allow_replace {
        fs::rename(src, dst)?;
    } else {
        // `rename` always replaces on Unix; a hard link fails if the name is taken.
        fs::hard_link(src, dst)?;
        fs::remove_file(src)?;
    }
    let dir = dst.parent().filter(|p| !p.as_os_str().is_empty());
    File::open(dir.unwrap_or_else(|| Path::new(".")))?.sync_all()
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn rename(src: &Path, dst: &Path, allow_replace: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_NORMAL, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
        SetFileAttributesW,
    };
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const RETRIES: u32 = 5;

    // std adds the `\\?\` prefix for long paths; the raw calls below need it from us.
    let wide = |p: &Path| -> io::Result<Vec<u16>> {
        let full = match (p.parent(), p.file_name()) {
            (Some(dir), Some(name)) if p.as_os_str().len() > 240 => dir.canonicalize()?.join(name),
            _ => p.to_path_buf(),
        };
        Ok(full.as_os_str().encode_wide().chain(Some(0)).collect())
    };
    let (src_w, dst_w) = (wide(src)?, wide(dst)?);
    let flags = if allow_replace {
        MOVEFILE_WRITE_THROUGH | MOVEFILE_REPLACE_EXISTING
    } else {
        MOVEFILE_WRITE_THROUGH
    };
    // The exported file must not inherit the temp file's hidden attribute.
    // SAFETY: `src_w` is a NUL-terminated UTF-16 buffer that outlives the call.
    if unsafe { SetFileAttributesW(src_w.as_ptr(), FILE_ATTRIBUTE_NORMAL) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut attempt = 0;
    loop {
        // SAFETY: both are NUL-terminated UTF-16 buffers that outlive the call.
        if unsafe { MoveFileExW(src_w.as_ptr(), dst_w.as_ptr(), flags) } != 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        // Antivirus and indexers briefly hold new files open.
        let busy = matches!(
            err.raw_os_error(),
            Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)
        );
        if !busy || attempt == RETRIES {
            return Err(err);
        }
        attempt += 1;
        std::thread::sleep(Duration::from_millis(50));
    }
}
