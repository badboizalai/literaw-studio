//! `LibraryIndex`: one writer thread, a pool of readers, self-repair (REQ-U02-07/-08).

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, mpsc};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, ErrorCode};

use super::migrate::{self, OpenError};

const MAX_IDLE_READERS: usize = 4;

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
    /// `false`: the file could not be replaced and the cache lives in memory.
    on_disk: bool,
}

/// Handle to `index.db`. Calls block; run them off the UI thread.
pub struct LibraryIndex {
    path: PathBuf,
    /// `None` only if rebuilding failed; the next call retries.
    state: RwLock<Option<State>>,
    generation: AtomicU64,
    set_aside: Mutex<Option<PathBuf>>,
}

impl LibraryIndex {
    /// Opens or creates the database. A damaged or locked file is renamed to
    /// `<name>.corrupt-<ts>` and replaced by an empty one.
    ///
    /// # Errors
    /// I/O or database failures that do not mean the file is unusable.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, IndexError> {
        let index = Self {
            path: path.into(),
            state: RwLock::new(None),
            generation: AtomicU64::new(0),
            set_aside: Mutex::new(None),
        };
        let state = index.build()?;
        *index.state.write().unwrap_or_else(PoisonError::into_inner) = Some(state);
        Ok(index)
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
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        state.as_ref().is_some_and(|s| s.on_disk)
    }

    /// Runs `f` on the writer thread.
    ///
    /// # Errors
    /// Whatever `f` returns, or a failed rebuild of a lost database.
    pub fn write<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, IndexError> {
        self.with_state(|state| state.writer.run(f))
    }

    /// Runs `f` on a pooled connection; does not wait for the writer.
    ///
    /// # Errors
    /// As for [`Self::write`].
    pub fn read<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, IndexError> {
        self.with_state(|state| {
            if !state.on_disk {
                return state.writer.run(move |conn| f(conn));
            }
            let idle = lock(&state.readers).pop();
            let conn = if let Some(conn) = idle {
                conn
            } else {
                let conn = Connection::open(&self.path)?;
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
        f: impl FnOnce(&State) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        if self.is_stale() {
            self.rebuild(None)?;
        }
        let (result, generation) = {
            let guard = self.state.read().unwrap_or_else(PoisonError::into_inner);
            let state = guard.as_ref().ok_or(IndexError::WriterStopped)?;
            (f(state), self.generation())
        };
        if let Err(IndexError::Sqlite(e)) = &result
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
        let guard = self.state.read().unwrap_or_else(PoisonError::into_inner);
        match guard.as_ref() {
            Some(state) => state.on_disk && !self.path.exists(),
            None => true,
        }
    }

    /// `corrupt`: the generation that reported corruption.
    fn rebuild(&self, corrupt: Option<u64>) -> Result<(), IndexError> {
        let mut guard = self.state.write().unwrap_or_else(PoisonError::into_inner);
        // Another thread may have rebuilt while we waited for the lock.
        let needed = match (corrupt, guard.as_ref()) {
            (_, None) => true,
            (Some(seen), Some(_)) => seen == self.generation(),
            (None, Some(state)) => state.on_disk && !self.path.exists(),
        };
        if needed {
            // Close the old connections before touching the files.
            *guard = None;
            *guard = Some(self.build()?);
            self.generation.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }

    fn build(&self) -> Result<State, IndexError> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if !self.path.exists() {
            // A leftover WAL must not be replayed into the new file.
            for suffix in ["-wal", "-shm"] {
                match std::fs::remove_file(with_suffix(&self.path, suffix)) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                }
            }
        }
        let conn = match migrate::open(&self.path) {
            Ok(conn) => Some(conn),
            Err(OpenError::Other(e)) => return Err(e.into()),
            Err(OpenError::Unusable) => {
                tracing::warn!("library index unusable, creating a new one");
                match self.move_aside() {
                    Ok(()) => match migrate::open(&self.path) {
                        Ok(conn) => Some(conn),
                        Err(OpenError::Other(e)) => return Err(e.into()),
                        Err(OpenError::Unusable) => None,
                    },
                    Err(e) => {
                        tracing::warn!(kind = ?e.kind(), "cannot rename library index");
                        None
                    }
                }
            }
        };
        let on_disk = conn.is_some();
        // shortcut: Windows cannot rename a file another process holds open; the
        // cache then stays in memory until restart.
        let mut conn = if let Some(conn) = conn {
            conn
        } else {
            let mut conn = Connection::open_in_memory()?;
            migrate::configure(&conn)?;
            if let Err(OpenError::Other(e)) = migrate::migrate(&mut conn) {
                return Err(e.into());
            }
            conn
        };
        super::thumb_cache::init_accounting(&mut conn)?;
        Ok(State {
            writer: Writer::spawn(conn)?,
            readers: Mutex::new(Vec::new()),
            on_disk,
        })
    }

    fn move_aside(&self) -> io::Result<()> {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let target = with_suffix(&self.path, &format!(".corrupt-{ts}"));
        std::fs::rename(&self.path, &target)?;
        // Keep the WAL next to its database so it is not applied to the new one.
        for suffix in ["-wal", "-shm"] {
            match std::fs::rename(
                with_suffix(&self.path, suffix),
                with_suffix(&target, suffix),
            ) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        *lock(&self.set_aside) = Some(target);
        Ok(())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    PathBuf::from(name)
}
