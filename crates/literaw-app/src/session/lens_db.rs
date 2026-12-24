//! The lens database of the app (SPEC-P10 REQ-P10-01): the lensfun XML shipped next to the program,
//! then the user's own files, read once in the background at startup.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::thread;

use literaw_core::optics::db::LensDb;

type Load = Box<dyn FnOnce() -> LensDb + Send>;

/// Shared by every session; kept in Tauri state.
#[derive(Clone)]
pub struct LensDbHandle(Arc<LazyLock<LensDb, Load>>);

impl LensDbHandle {
    /// Starts loading `dirs`; a later folder wins over an earlier one. Never fails: without a
    /// usable file the database is empty and every image has "no profile".
    #[must_use]
    pub fn start(dirs: Vec<PathBuf>) -> Self {
        let load: Load = Box::new(move || load(&dirs));
        let handle = Self(Arc::new(LazyLock::new(load)));
        let db = handle.clone();
        let spawned = thread::Builder::new()
            .name("lens-db".into())
            .spawn(move || {
                let _ = db.get();
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "lens database loads with the first image");
        }
        handle
    }

    /// Waits for the load if it still runs; not for the UI thread.
    #[must_use]
    pub fn get(&self) -> &LensDb {
        &self.0
    }
}

fn load(dirs: &[PathBuf]) -> LensDb {
    let (db, errors) = LensDb::load(dirs);
    for (path, e) in errors {
        // The folder may hold the user name; the file name is enough to find it.
        let file = path.file_name().unwrap_or_default();
        tracing::warn!(?file, error = %e, "lens database file skipped");
    }
    let (lenses, cameras) = (db.profiles().len(), db.cameras().len());
    if lenses == 0 {
        tracing::warn!("no lens database, images open without a lens profile");
    } else {
        tracing::info!(lenses, cameras, "lens database loaded");
    }
    db
}
