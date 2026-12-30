//! `LibraryIndex`: one writer thread, a pool of readers, self-repair (REQ-U02-07/-08).

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, ErrorCode, OpenFlags};

use super::migrate::{self, OpenError};

const MAX_IDLE_READERS: usize = 4;
const RENAME_RETRIES: u32 = 10;
const RENAME_RETRY_DELAY: Duration = Duration::from_millis(100);

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// Messages never carry a path (REQ-U02-26).
#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error("library index database error: {:?}", .0.sqlite_error_code())]
    Sqlite(#[from] rusqlite::Error),
    #[error("library index I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("library index writer thread stopped")]
    WriterStopped,
    #[error("library index is temporarily read-only")]
    ReadOnly,
}

struct Writer {
    tx: Option<mpsc::Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    fn spawn(mut conn: Connection) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("library-db-writer".into())
            .spawn(move || rx.into_iter().for_each(|job| job(&mut conn)))?;
        Ok(Self {
            tx: Some(tx),
            thread: Some(thread),
        })
    }

    fn run<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, IndexError> {
        let (reply, result) = mpsc::channel();
        let job: Job = Box::new(move |conn| {
            // The caller is blocked on `result`, so the send cannot fail.
            let _ = reply.send(f(conn));
        });
        self.tx
            .as_ref()
            .and_then(|tx| tx.send(job).ok())
            .ok_or(IndexError::WriterStopped)?;
        Ok(result.recv().map_err(|_| IndexError::WriterStopped)??)
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // Close the channel first, then wait so the connection is closed on return.
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct State {
    writer: Writer,
    readers: Mutex<Vec<Connection>>,
    /// Why the file could not be replaced; the cache then lives in memory.
    replace_error: Option<Arc<IndexError>>,
}

impl State {
    fn on_disk(&self) -> bool {
        self.replace_error.is_none()
    }
}

struct Inner {
    path: PathBuf,
    /// `None` only while rebuilding or frozen for `paths_move`.
    state: Option<State>,
    /// True during `paths_move`: writes fail with [`IndexError::ReadOnly`], reads use a
    /// short-lived immutable connection that never touches WAL/SHM.
    read_only: bool,
}

/// Exclusive guard returned by [`LibraryIndex::begin_move`]. Dropping without [`Self::commit`]
/// restores the original index path so the database stays usable after a cancel or failure.
pub struct IndexMoveGuard {
    index: Arc<LibraryIndex>,
    finished: bool,
}

impl IndexMoveGuard {
    /// Switches the index to `new_path`, clears the read-only lock, and reopens connections.
    ///
    /// # Errors
    /// If opening `new_path` fails, the index falls back to reopening its previous path.
    pub fn commit(mut self, new_path: PathBuf) -> Result<(), IndexError> {
        self.finished = true;
        self.index.finish_move(Some(new_path))
    }

    /// Aborts the move and reopens the index at its original path.
    pub fn abort(mut self) {
        self.finished = true;
        let _ = self.index.finish_move(None);
    }
}

impl Drop for IndexMoveGuard {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.index.finish_move(None);
        }
    }
}

/// Handle to `index.db`. Calls block; run them off the UI thread.
pub struct LibraryIndex {
    inner: RwLock<Inner>,
    generation: AtomicU64,
    set_aside: Mutex<Option<PathBuf>>,
}

impl LibraryIndex {
    /// Opens or creates the database. A damaged or locked file is renamed to
    /// `<name>.corrupt-<ts>` and replaced by an empty one. If it cannot be renamed it stays
    /// untouched, the cache lives in memory and [`Self::replace_error`] tells why.
    ///
    /// # Errors
    /// I/O or database failures that do not mean the file is unusable.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, IndexError> {
        let path = path.into();
        let set_aside = Mutex::new(None);
        let state = build_at(&path, &set_aside)?;
        Ok(Self {
            inner: RwLock::new(Inner {
                path,
                state: Some(state),
                read_only: false,
            }),
            generation: AtomicU64::new(0),
            set_aside,
        })
    }

    /// Active path of `index.db`.
    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .path
            .clone()
    }

    /// True while a `paths_move` operation holds the write lock.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .read_only
    }

    /// Checkpoints WAL (`TRUNCATE`), closes all pooled readers and the writer connection, and
    /// locks writes while allowing read-only queries (`paths_move`, REQ-U09-18).
    ///
    /// # Errors
    /// [`IndexError::ReadOnly`] if already frozen, or a SQLite/I/O error if checkpointing fails.
    pub fn begin_move(self: &Arc<Self>) -> Result<IndexMoveGuard, IndexError> {
        let mut guard = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        if guard.read_only {
            return Err(IndexError::ReadOnly);
        }
        if let Some(state) = guard.state.take() {
            // Drop pooled readers first so SQLite can checkpoint and truncate the WAL.
            lock(&state.readers).clear();
            let checkpoint = if state.on_disk() {
                state.writer.run(|conn| {
                    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                        r.get::<_, i64>(0)
                    })
                })
            } else {
                Ok(0)
            };
            match checkpoint {
                Ok(0) => {
                    // Dropping `state` joins the writer thread and closes the last SQLite handle,
                    // removing `-wal` and `-shm` cleanly.
                    drop(state);
                }
                Ok(_) => {
                    guard.state = Some(state);
                    return Err(IndexError::Sqlite(rusqlite::Error::SqliteFailure(
                        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
                        None,
                    )));
                }
                Err(err) => {
                    guard.state = Some(state);
                    return Err(err);
                }
            }
        }
        guard.read_only = true;
        Ok(IndexMoveGuard {
            index: Arc::clone(self),
            finished: false,
        })
    }

    fn finish_move(&self, new_path: Option<PathBuf>) -> Result<(), IndexError> {
        let mut guard = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        let target = new_path.as_deref().unwrap_or(&guard.path);
        match build_at(target, &self.set_aside) {
            Ok(state) => {
                if let Some(path) = new_path {
                    guard.path = path;
                }
                guard.state = Some(state);
                guard.read_only = false;
                self.generation.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            Err(err) => {
                guard.state = build_at(&guard.path, &self.set_aside).ok();
                guard.read_only = false;
                Err(err)
            }
        }
    }

    /// Bumped each time the database is rebuilt while running; the caller then
    /// rescans the open folder.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Where the last unusable database was moved, if any.
    pub fn set_aside(&self) -> Option<PathBuf> {
        lock(&self.set_aside).clone()
    }

    /// `false` when the cache is only in memory for this session.
    pub fn is_persistent(&self) -> bool {
        let inner = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        inner.state.as_ref().is_some_and(State::on_disk)
    }

    /// Why the unusable database was left in place, when [`Self::is_persistent`] is `false`.
    pub fn replace_error(&self) -> Option<Arc<IndexError>> {
        let inner = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        inner.state.as_ref()?.replace_error.clone()
    }

    /// Runs `f` on the writer thread.
    ///
    /// # Errors
    /// Whatever `f` returns, [`IndexError::ReadOnly`] while moving, or a failed rebuild.
    pub fn write<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, IndexError> {
        if self.is_read_only() {
            return Err(IndexError::ReadOnly);
        }
        self.with_state(|inner| {
            if inner.read_only {
                return Err(IndexError::ReadOnly);
            }
            let state = inner.state.as_ref().ok_or(IndexError::WriterStopped)?;
            state.writer.run(f)
        })
    }

    /// Runs `f` on a pooled connection; does not wait for the writer. While frozen for
    /// `paths_move`, runs on a short-lived immutable read-only connection without touching WAL/SHM.
    ///
    /// # Errors
    /// As for [`Self::write`].
    pub fn read<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, IndexError> {
        self.with_state(|inner| {
            if inner.read_only {
                let uri = sqlite_immutable_uri(&inner.path);
                let conn = Connection::open_with_flags(
                    uri,
                    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
                )?;
                return Ok(f(&conn)?);
            }
            let state = inner.state.as_ref().ok_or(IndexError::WriterStopped)?;
            if !state.on_disk() {
                return state.writer.run(move |conn| f(conn));
            }
            let idle = lock(&state.readers).pop();
            let conn = if let Some(conn) = idle {
                conn
            } else {
                let conn = Connection::open(&inner.path)?;
                migrate::configure(&conn)?;
                conn
            };
            let result = f(&conn);
            let mut readers = lock(&state.readers);
            if readers.len() < MAX_IDLE_READERS {
                readers.push(conn);
            }
            Ok(result?)
        })
    }

    fn with_state<T>(
        &self,
        f: impl FnOnce(&Inner) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        if self.is_stale() {
            self.rebuild(None)?;
        }
        let (result, generation, read_only) = {
            let guard = self.inner.read().unwrap_or_else(PoisonError::into_inner);
            (f(&guard), self.generation(), guard.read_only)
        };
        if !read_only
            && let Err(IndexError::Sqlite(e)) = &result
            && matches!(
                e.sqlite_error_code(),
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
            )
        {
            self.rebuild(Some(generation))?;
        }
        result
    }

    /// The file was deleted under us, or a previous rebuild failed.
    fn is_stale(&self) -> bool {
        let guard = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        if guard.read_only {
            return false;
        }
        match guard.state.as_ref() {
            Some(state) => state.on_disk() && !guard.path.exists(),
            None => true,
        }
    }

    /// `corrupt`: the generation that reported corruption.
    fn rebuild(&self, corrupt: Option<u64>) -> Result<(), IndexError> {
        let mut guard = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        if guard.read_only {
            return Ok(());
        }
        // Another thread may have rebuilt while we waited for the lock.
        let needed = match (corrupt, guard.state.as_ref()) {
            (_, None) => true,
            (Some(seen), Some(_)) => seen == self.generation(),
            (None, Some(state)) => state.on_disk() && !guard.path.exists(),
        };
        if needed {
            // Close the old connections before touching the files.
            guard.state = None;
            guard.state = Some(build_at(&guard.path, &self.set_aside)?);
            self.generation.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

fn build_at(path: &Path, set_aside: &Mutex<Option<PathBuf>>) -> Result<State, IndexError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if !path.exists() {
        // A leftover WAL must not be replayed into the new file.
        for suffix in ["-wal", "-shm"] {
            match std::fs::remove_file(with_suffix(path, suffix)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
    }
    let mut opened = migrate::open(path);
    let mut replace_error = None;
    if matches!(opened, Err(OpenError::Unusable)) {
        tracing::warn!("library index unusable, creating a new one");
        match move_aside(path, set_aside) {
            Ok(()) => opened = migrate::open(path),
            Err(e) => replace_error = Some(e),
        }
    }
    let mut conn = match opened {
        Ok(conn) => conn,
        Err(OpenError::Other(e)) => return Err(e.into()),
        // shortcut: Windows cannot rename a file another process holds open; the
        // cache then stays in memory until restart.
        Err(OpenError::Unusable) => {
            let e = replace_error.get_or_insert_with(|| io::ErrorKind::ResourceBusy.into());
            tracing::error!(error = %e, "library index not replaced, using memory");
            let mut conn = Connection::open_in_memory()?;
            migrate::configure(&conn)?;
            if let Err(OpenError::Other(e)) = migrate::migrate(&mut conn) {
                return Err(e.into());
            }
            conn
        }
    };
    super::thumb_cache::init_accounting(&mut conn)?;
    Ok(State {
        writer: Writer::spawn(conn)?,
        readers: Mutex::new(Vec::new()),
        replace_error: replace_error.map(|e| Arc::new(e.into())),
    })
}

fn move_aside(path: &Path, set_aside: &Mutex<Option<PathBuf>>) -> io::Result<()> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let target = with_suffix(path, &format!(".corrupt-{ts}"));
    rename_retrying(path, &target)?;
    // Keep the WAL next to its database so it is not applied to the new one.
    for suffix in ["-wal", "-shm"] {
        match rename_retrying(&with_suffix(path, suffix), &with_suffix(&target, suffix)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                // Put everything back: a database without its WAL loses commits.
                for suffix in ["-wal", ""] {
                    let _ =
                        std::fs::rename(with_suffix(&target, suffix), with_suffix(path, suffix));
                }
                return Err(e);
            }
            _ => {}
        }
    }
    *lock(set_aside) = Some(target);
    Ok(())
}

/// Renames `from`, waiting for short-lived holders (antivirus, indexer) on Windows.
fn rename_retrying(from: &Path, to: &Path) -> io::Result<()> {
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    let mut retries = if cfg!(windows) { RENAME_RETRIES } else { 0 };
    loop {
        match std::fs::rename(from, to) {
            Err(e)
                if retries > 0
                    && matches!(
                        e.raw_os_error(),
                        Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)
                    ) =>
            {
                retries -= 1;
                std::thread::sleep(RENAME_RETRY_DELAY);
            }
            result => return result,
        }
    }
}

/// Builds a SQLite URI (`file:...?mode=ro&immutable=1`) that opens `path` read-only without
/// creating `-wal` or `-shm` sidefiles, preserving UTF-8 characters and escaping `?`, `#`, `%`.
fn sqlite_immutable_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let normalized = if cfg!(windows) {
        let stripped = if let Some(share) = raw.strip_prefix(r"\\?\UNC\") {
            format!("//{share}")
        } else {
            raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_owned()
        };
        stripped.replace('\\', "/")
    } else {
        raw.into_owned()
    };
    let mut uri = String::with_capacity(normalized.len() + 32);
    if cfg!(windows) && normalized.starts_with("//") {
        // UNC path with empty URI authority: `file:////server/share/...`
        uri.push_str("file://");
    } else {
        uri.push_str("file:");
        if cfg!(windows) && !normalized.starts_with('/') {
            uri.push('/');
        }
    }
    for ch in normalized.chars() {
        match ch {
            '%' => uri.push_str("%25"),
            '?' => uri.push_str("%3F"),
            '#' => uri.push_str("%23"),
            other => uri.push(other),
        }
    }
    uri.push_str("?mode=ro&immutable=1");
    uri
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    // TC-INT-SET-009 (index guard): WAL checkpoint, read-only lock, Unicode immutable read, commit & abort.
    #[test]
    fn move_guard_checkpoints_locks_writes_allows_reads_and_switches_path() {
        let root =
            std::env::temp_dir().join(format!("literaw-io-index-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src_dir = root.join("Cache #1 50% Ảnh");
        let dest_dir = root.join("Đích Mới #2");
        let src_db = src_dir.join("index.db");
        let dest_db = dest_dir.join("index.db");

        let index = Arc::new(LibraryIndex::open(&src_db).expect("open"));
        index
            .write(|c| {
                c.execute(
                    "INSERT INTO folders (id, path, image_count) VALUES ('f1', '/a', 7)",
                    [],
                )
            })
            .expect("insert");

        // Begin move: checkpoints WAL, closes writer/readers, locks writes, allows reads.
        let guard = index.begin_move().expect("begin_move");
        assert!(index.is_read_only());
        assert!(matches!(
            index.write(|c| c.execute("UPDATE folders SET image_count = 8 WHERE id = 'f1'", [])),
            Err(IndexError::ReadOnly)
        ));
        let count: i64 = index
            .read(|c| {
                c.query_row("SELECT image_count FROM folders WHERE id = 'f1'", [], |r| {
                    r.get(0)
                })
            })
            .expect("read while frozen");
        assert_eq!(count, 7);

        // Dropping guard aborts and restores writeability at src_db.
        guard.abort();
        assert!(!index.is_read_only());
        index
            .write(|c| c.execute("UPDATE folders SET image_count = 9 WHERE id = 'f1'", []))
            .expect("write after abort");

        // Second move: copy file, commit to dest_db, verify src can be deleted and dest works.
        let guard = index.begin_move().expect("begin_move 2");
        std::fs::create_dir_all(&dest_dir).expect("mkdir dest");
        std::fs::copy(&src_db, &dest_db).expect("copy db");
        guard.commit(dest_db.clone()).expect("commit");
        assert_eq!(index.path(), dest_db);
        assert!(!index.is_read_only());
        std::fs::remove_file(&src_db).expect("delete old db");

        let moved_count: i64 = index
            .read(|c| {
                c.query_row("SELECT image_count FROM folders WHERE id = 'f1'", [], |r| {
                    r.get(0)
                })
            })
            .expect("read moved");
        assert_eq!(moved_count, 9);
        drop(index);
        let _ = std::fs::remove_dir_all(&root);
    }
}
