//! Which AI models may run, and where their verified files are (SPEC-M02). No network code.
#![forbid(unsafe_code)]

mod lock_loader;
mod signature;
mod store;

use std::{
    io,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

pub use signature::MODELS_PUBKEYS;

use crate::runtime::{
    AiError, BuildProfile, Date, GateDecision, GateReason, LockEntry, LockFile, ModelLock,
    Precision, ResolvedModel, license_gate,
};
use store::ModelStore;

fn io_error(error: &io::Error) -> AiError {
    AiError::Runtime(format!("model store: {error}"))
}

/// Trust settings. The app uses [`Policy::production`]; only tests build their own.
#[derive(Debug, Clone)]
pub struct Policy {
    pub profile: BuildProfile,
    /// The `dev-models` cargo feature.
    pub dev_models: bool,
    pub app_version: String,
    pub bundled_lock: Vec<u8>,
    pub pubkeys: Vec<[u8; 32]>,
    pub today: fn() -> Result<Date, String>,
}

impl Policy {
    #[must_use]
    pub fn production() -> Self {
        Self {
            profile: if cfg!(debug_assertions) {
                BuildProfile::Dev
            } else {
                BuildProfile::Release
            },
            dev_models: cfg!(feature = "dev-models"),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            bundled_lock: lock_loader::BUNDLED.to_vec(),
            pubkeys: MODELS_PUBKEYS.to_vec(),
            today: lock_loader::today,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelState {
    Absent,
    /// The fp32 file is present with the right size; `resolve` still checks its hash.
    Ready,
    /// Not installed, but the store has another version of it.
    Update,
    Revoked,
    /// Refused by the license gate.
    Blocked,
}

#[derive(Debug, Clone)]
pub struct ModelStatus {
    pub entry: LockEntry,
    pub state: ModelState,
}

#[derive(Debug)]
struct Active {
    lock: ModelLock,
    from_update: bool,
}

#[derive(Debug)]
pub struct ModelRegistry {
    store: ModelStore,
    policy: Policy,
    active: Mutex<Active>,
}

impl ModelRegistry {
    /// Starts with the newest of the bundled lock and the last applied update, whose signature is
    /// checked again. An unusable update is logged and ignored.
    ///
    /// # Errors
    /// [`AiError::Lock`] if the bundled lock is invalid.
    pub fn open(bundled_dir: PathBuf, store_dir: PathBuf, policy: Policy) -> Result<Self, AiError> {
        let bundled = lock_loader::parse(&policy.bundled_lock)?;
        let seq = bundled.lock_seq.unwrap_or(0);
        let update = match lock_loader::read_cached(&store_dir) {
            Ok(None) => None,
            Ok(Some((lock, sig))) => Some(lock_loader::check_update(&lock, &sig, &policy, seq))
                .transpose()
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "cached model lock ignored");
                    None
                }),
            Err(error) => {
                tracing::warn!(%error, "cached model lock unreadable");
                None
            }
        };
        let from_update = update.is_some();
        Ok(Self {
            store: ModelStore::new(bundled_dir, store_dir),
            policy,
            active: Mutex::new(Active {
                lock: update.unwrap_or(bundled),
                from_update,
            }),
        })
    }

    fn active(&self) -> MutexGuard<'_, Active> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Entries of a downloaded lock always face the release rules, so an update can only add
    /// shipped models, never `dev_only` ones.
    fn gate(&self, entry: &LockEntry, from_update: bool) -> Result<(), GateReason> {
        let profile = if from_update {
            BuildProfile::Release
        } else {
            self.policy.profile
        };
        let today = (self.policy.today)().map_err(|_| GateReason::ApprovalExpired)?;
        match license_gate(entry, profile, self.policy.dev_models, today) {
            GateDecision::Allowed => Ok(()),
            GateDecision::Denied(reason) => Err(reason),
        }
    }

    /// GPU configurations excluded by the active model lock.
    #[must_use]
    pub fn blocklist(&self) -> Vec<crate::runtime::BlocklistRule> {
        self.active().lock.blocklist.clone()
    }

    /// All models of the active lock. Does not hash files.
    #[must_use]
    pub fn list(&self) -> Vec<ModelStatus> {
        let active = self.active();
        let state = |entry: &LockEntry| match self.gate(entry, active.from_update) {
            Err(GateReason::Revoked) => ModelState::Revoked,
            Err(_) => ModelState::Blocked,
            Ok(()) if self.is_installed(entry) => ModelState::Ready,
            Ok(()) if self.store.has_other_version(entry) => ModelState::Update,
            Ok(()) => ModelState::Absent,
        };
        active
            .lock
            .models
            .iter()
            .map(|entry| ModelStatus {
                entry: entry.clone(),
                state: state(entry),
            })
            .collect()
    }

    /// The CPU fallback always needs fp32 (DEC-052), so that file decides.
    fn is_installed(&self, entry: &LockEntry) -> bool {
        let Ok(Some(file)) = onnx_file(entry, Precision::Fp32) else {
            return false;
        };
        self.store
            .copies(entry, file)
            .iter()
            .any(|path| path.metadata().is_ok_and(|meta| meta.len() == file.size))
    }

    /// Finds a runnable file for `id`: `prefer` if it is installed, else fp32.
    ///
    /// # Errors
    /// `Gate`, `ModelRequired` if no file is installed, `Integrity` if no copy of the file matches
    /// the lock (bad ones are quarantined), `Lock`, or `Runtime` for an unknown id or an I/O error.
    pub fn resolve(&self, id: &str, prefer: Precision) -> Result<ResolvedModel, AiError> {
        let (entry, from_update) = self.entry(id)?;
        self.check_gate(&entry, from_update)?;
        for precision in [prefer, Precision::Fp32] {
            if let Some(file) = onnx_file(&entry, precision)?
                && let Some(path) = self.store.find_verified(&entry, file)?
            {
                return Ok(ResolvedModel {
                    file: file.clone(),
                    entry: Arc::new(entry),
                    path,
                });
            }
        }
        let missing = entry
            .files
            .iter()
            .filter(|f| f.format == "onnx" && self.store.copies(&entry, f).is_empty());
        Err(AiError::ModelRequired {
            model_id: id.to_owned(),
            size_bytes: missing.map(|f| f.size).sum(),
        })
    }

    /// The files of `id` with no verified copy, each with the store path it belongs to.
    pub(crate) fn missing_files(&self, id: &str) -> Result<Vec<(LockFile, PathBuf)>, AiError> {
        let (entry, from_update) = self.entry(id)?;
        self.check_gate(&entry, from_update)?;
        let dir = self.store.store_dir.join(&entry.id).join(&entry.version);
        let mut missing = Vec::new();
        for file in &entry.files {
            match self.store.find_verified(&entry, file) {
                Ok(Some(_)) => {}
                // A bad copy was quarantined just now.
                Ok(None) | Err(AiError::Integrity { .. }) => {
                    missing.push((file.clone(), dir.join(&file.name)));
                }
                Err(error) => return Err(error),
            }
        }
        Ok(missing)
    }

    fn entry(&self, id: &str) -> Result<(LockEntry, bool), AiError> {
        let active = self.active();
        let entry = active.lock.models.iter().find(|m| m.id == id).cloned();
        let entry = entry.ok_or_else(|| AiError::Runtime(format!("unknown model {id:?}")))?;
        Ok((entry, active.from_update))
    }

    fn check_gate(&self, entry: &LockEntry, from_update: bool) -> Result<(), AiError> {
        self.gate(entry, from_update).map_err(|reason| {
            tracing::warn!(model_id = %entry.id, ?reason, "model blocked by the license gate");
            AiError::Gate(reason)
        })
    }

    /// Verifies, stores and activates a downloaded lock (REQ-M02-05). Returns its `lock_seq`.
    ///
    /// # Errors
    /// On any failure the active lock stays as it was.
    pub fn apply_signed_lock(&self, lock: &[u8], sig: &[u8]) -> Result<u64, AiError> {
        // Held throughout, so two updates cannot pass the `lock_seq` check together.
        let mut active = self.active();
        let current = active.lock.lock_seq.unwrap_or(0);
        let applied =
            lock_loader::check_update(lock, sig, &self.policy, current).and_then(|update| {
                lock_loader::write_cached(&self.store.store_dir, lock, sig)
                    .map_err(|e| io_error(&e))?;
                Ok(update)
            });
        match applied {
            Ok(update) => {
                let seq = update.lock_seq.unwrap_or(0);
                *active = Active {
                    lock: update,
                    from_update: true,
                };
                Ok(seq)
            }
            Err(error) => {
                tracing::warn!(%error, "model lock update rejected");
                Err(error)
            }
        }
    }
}

/// The ONNX file of `entry` with this precision. Two of them would make the choice a guess.
fn onnx_file(entry: &LockEntry, precision: Precision) -> Result<Option<&LockFile>, AiError> {
    let mut files = entry
        .files
        .iter()
        .filter(|f| f.format == "onnx" && f.precision == Some(precision));
    match (files.next(), files.next()) {
        (Some(_), Some(_)) => Err(AiError::Lock(format!(
            "{} has several {precision:?} ONNX files",
            entry.id
        ))),
        (file, _) => Ok(file),
    }
}
