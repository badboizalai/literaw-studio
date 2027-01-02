//! Installed and portable state roots (SPEC-D01 §2.6).

use std::env;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

static PATHS: OnceLock<AppPaths> = OnceLock::new();

#[derive(Clone, Debug)]
pub struct AppPaths {
    config: PathBuf,
    data_local: PathBuf,
    portable: bool,
}

impl AppPaths {
    /// Resolves roots from the running executable and the supplied Windows AppData directories.
    ///
    /// # Errors
    /// Returns an error if the executable has no parent or its portable marker cannot be read.
    pub fn resolve(
        exe: &Path,
        roaming_app_data: Option<&Path>,
        local_app_data: Option<&Path>,
    ) -> io::Result<Self> {
        let bin = exe.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "executable has no parent")
        })?;
        match fs::symlink_metadata(bin.join("portable.flag")) {
            Ok(marker) if marker.is_file() => {
                let data_local = bin.join("data");
                return Ok(Self {
                    config: data_local.join("config"),
                    data_local,
                    portable: true,
                });
            }
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
        let temp = env::temp_dir();
        Ok(Self {
            config: roaming_app_data
                .or(local_app_data)
                .unwrap_or(&temp)
                .join("LiteRAW"),
            data_local: local_app_data.unwrap_or(&temp).join("LiteRAW"),
            portable: false,
        })
    }

    /// The roots for this process. The marker is read once during application bootstrap.
    ///
    /// # Errors
    /// Returns an error if the executable location or portable marker cannot be read.
    pub fn current() -> io::Result<&'static Self> {
        if let Some(paths) = PATHS.get() {
            return Ok(paths);
        }
        let exe = env::current_exe()?;
        let roaming = env::var_os("APPDATA").map(PathBuf::from);
        let local = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let paths = Self::resolve(&exe, roaming.as_deref(), local.as_deref())?;
        Ok(PATHS.get_or_init(|| paths))
    }

    #[must_use]
    pub fn is_portable(&self) -> bool {
        self.portable
    }

    #[must_use]
    pub fn config(&self) -> &Path {
        &self.config
    }

    #[must_use]
    pub fn data_local(&self) -> &Path {
        &self.data_local
    }

    #[must_use]
    pub fn webview_data(&self) -> PathBuf {
        self.data_local.join("webview")
    }

    #[must_use]
    pub fn crash_dir(&self) -> PathBuf {
        self.data_local.join("crash")
    }

    #[must_use]
    pub fn logs_dir(&self, configured: Option<&Path>) -> PathBuf {
        configured
            .and_then(|dir| self.storage_override(dir))
            .map_or_else(|| self.data_local.join("logs"), Path::to_path_buf)
    }

    /// Returns overrides confined to the portable data directory. Existing ancestor links
    /// are resolved before accepting a path, including when the destination is still missing.
    #[must_use]
    pub fn storage_override<'a>(&self, path: &'a Path) -> Option<&'a Path> {
        if !self.portable {
            return Some(path);
        }
        if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
            return None;
        }
        let root = self.data_local.canonicalize().ok()?;
        for ancestor in path.ancestors() {
            match fs::symlink_metadata(ancestor) {
                Ok(_) => {
                    let resolved = ancestor.canonicalize().ok()?;
                    return (resolved.starts_with(&root) && (ancestor != path || resolved != root))
                        .then_some(path);
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return None,
            }
        }
        None
    }

    pub(crate) fn prepare_portable(&self) -> io::Result<()> {
        if !self.portable {
            return Ok(());
        }
        fs::create_dir_all(&self.data_local)?;
        let bin = self
            .data_local
            .parent()
            .ok_or(io::ErrorKind::InvalidInput)?;
        if self.data_local.canonicalize()? != bin.canonicalize()?.join("data") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        for relative in [
            "config",
            "config/settings.json",
            "config/onboarding.json",
            "config/presets",
            "config/lensfun-db",
            "config/profiles",
            "config/luts",
            "config/export-presets",
            "cache",
            "models",
            "logs",
            "crash",
            "queue",
            "samples",
            "temp",
            "webview",
        ] {
            if self
                .storage_override(&self.data_local.join(relative))
                .is_none()
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        for dir in [&self.data_local, &self.config, &self.webview_data()] {
            fs::create_dir_all(dir)?;
            probe_write(dir)?;
        }
        Ok(())
    }
}

fn probe_write(dir: &Path) -> io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    loop {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".literaw-write-{}-{seq}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => {
                drop(file);
                return fs::remove_file(path);
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
    }
}
