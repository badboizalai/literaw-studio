//! `ai_*` commands (SPEC-M02 `contracts/ipc-ai.md`). The logic is on [`AiState`]; the commands
//! only move it off the UI thread.

use super::commands::blocking;
use super::error::{ErrorCode, IpcError};
use super::events::{AiModelReady, AiModelRequired, AiModelState, emit_checked};
use super::jobs::{JobHandle, JobId, JobKind, JobRegistry};
use crate::net::models::{HttpModelFetcher, free_space};
use literaw_ai::cache::AiResultCache;
use literaw_ai::download::{DownloadProgress, ModelDownloader, ModelFetcher as _};
use literaw_ai::provider::dxgi;
use literaw_ai::registry::{ModelRegistry, ModelState, ModelStatus, Policy};
use literaw_ai::runtime::{AiError, License, LockEntry, LockFile, Precision};
use literaw_core::settings::Settings;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Runtime};
use zip::ZipArchive;

/// Largest offline pack (`cdn-layout.md` §4).
const MAX_PACK_BYTES: u64 = 1 << 30;
const MAX_MANIFEST_BYTES: u64 = 1 << 20;
const MANIFEST: &str = "manifest.json";
/// `cache.ai_max_mb` default, until the settings are applied.
const CACHE_MAX_BYTES: u64 = 2048 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum AiModelStateDto {
    Absent,
    Downloading,
    Ready,
    Update,
    Revoked,
    Blocked,
}

/// The three license ids of a model; `null` if the lock has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AiLicenses {
    pub code: Option<String>,
    pub weights: Option<String>,
    pub dataset: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiModelDto {
    pub id: String,
    pub task: String,
    pub version: String,
    pub size_bytes: u32,
    pub state: AiModelStateDto,
    pub precision: Vec<String>,
    pub licenses: AiLicenses,
    pub attribution: Option<String>,
    pub bundled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct AiEnsureResult {
    pub state: AiModelStateDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiFreed {
    pub freed_bytes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiImported {
    pub model_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiAdapterDto {
    pub luid_hash: String,
    pub name: String,
    pub vram_mb: u32,
    pub integrated: bool,
    pub blocked: bool,
    pub block_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiActiveAdapter {
    pub name: String,
    pub vram_mb: u32,
    pub integrated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiHealth {
    pub bad_configs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiRuntimeDto {
    pub initialized: bool,
    pub provider: Option<String>,
    pub adapter: Option<AiActiveAdapter>,
    pub vram_budget_mb: Option<u32>,
    pub loaded: Vec<String>,
    pub degraded: bool,
    pub health: AiHealth,
}

/// Events of this module, as [`AiState`] hands them out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiEvent {
    Required(AiModelRequired),
    Ready(AiModelReady),
    State(AiModelState),
}

pub trait AiEventSink: Send + Sync + 'static {
    fn emit(&self, event: AiEvent);
}

impl<R: Runtime> AiEventSink for AppHandle<R> {
    fn emit(&self, event: AiEvent) {
        let _ = match event {
            AiEvent::Required(e) => emit_checked(self, &e),
            AiEvent::Ready(e) => emit_checked(self, &e),
            AiEvent::State(e) => emit_checked(self, &e),
        };
    }
}

/// Where the models come from and go to.
pub struct AiConfig {
    /// `%LOCALAPPDATA%/LiteRAW`.
    pub data_dir: PathBuf,
    /// `<install_dir>/resources/models`.
    pub bundled_dir: PathBuf,
    pub policy: Policy,
    /// `https://{MODELS_HOST}`.
    pub base_url: String,
    /// Waits between download retries.
    pub backoff: [Duration; 3],
}

pub struct AiState {
    registry: Arc<ModelRegistry>,
    downloader: ModelDownloader,
    fetcher: Arc<HttpModelFetcher>,
    data_dir: PathBuf,
    models_dir: PathBuf,
    events: Arc<dyn AiEventSink>,
    /// One entry per running download job.
    downloading: Mutex<Vec<String>>,
    /// Setting `cache.ai_max_mb`, in bytes.
    cache_max: AtomicU64,
    /// GPU of the pipeline while `ai.adapter` is `follow_pipeline` (REQ-M02-25).
    pipeline_adapter: Mutex<Option<AiActiveAdapter>>,
}

impl AiState {
    /// Opens the model registry. Loads no runtime and opens no connection.
    ///
    /// # Errors
    /// The bundled lock or `base_url` is invalid.
    pub fn new(config: AiConfig, events: Arc<dyn AiEventSink>) -> Result<Self, IpcError> {
        let models_dir = config.data_dir.join("models");
        Self::with_models_dir(config, events, models_dir)
    }

    /// Opens the registry with the startup model directory resolved from storage settings.
    ///
    /// # Errors
    /// The bundled lock or `base_url` is invalid.
    pub fn with_models_dir(
        config: AiConfig,
        events: Arc<dyn AiEventSink>,
        models_dir: PathBuf,
    ) -> Result<Self, IpcError> {
        let fetcher = HttpModelFetcher::new(&config.base_url)
            .map_err(|_| IpcError::new(ErrorCode::InvalidArg))?;
        let fetcher = Arc::new(fetcher);
        let registry = ModelRegistry::open(config.bundled_dir, models_dir.clone(), config.policy)
            .map_err(|e| ipc_error(&e, ""))?;
        let registry = Arc::new(registry);
        let downloader = ModelDownloader::new(
            Arc::clone(&registry),
            Arc::clone(&fetcher) as _,
            config.base_url,
            free_space,
        )
        .with_backoff(config.backoff);
        Ok(Self {
            registry,
            downloader,
            fetcher,
            data_dir: config.data_dir,
            models_dir,
            events,
            downloading: Mutex::default(),
            cache_max: AtomicU64::new(CACHE_MAX_BYTES),
            pipeline_adapter: Mutex::default(),
        })
    }

    pub(crate) fn registry(&self) -> &Arc<ModelRegistry> {
        &self.registry
    }

    /// Setting `privacy.air_gapped`.
    pub fn set_air_gapped(&self, on: bool) {
        self.fetcher.set_air_gapped(on);
    }

    #[must_use]
    pub fn is_air_gapped(&self) -> bool {
        self.fetcher.is_offline()
    }

    /// Applies `privacy.air_gapped` and `cache.ai_max_mb` without a restart (REQ-U09-16).
    pub fn apply_settings(&self, settings: &Settings) {
        self.set_air_gapped(settings.privacy.air_gapped);
        self.cache_max
            .store(u64::from(settings.cache.ai_max_mb) << 20, Ordering::Relaxed);
    }

    /// Current `cache.ai_max_mb`, in bytes.
    #[must_use]
    pub fn cache_max_bytes(&self) -> u64 {
        self.cache_max.load(Ordering::Relaxed)
    }

    fn downloading(&self) -> MutexGuard<'_, Vec<String>> {
        self.downloading
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn store_dir(&self) -> &Path {
        &self.models_dir
    }

    fn status(&self, model_id: &str) -> Result<ModelStatus, IpcError> {
        let found = self.registry.list();
        found
            .into_iter()
            .find(|s| s.entry.id == model_id)
            .ok_or_else(|| IpcError::new(ErrorCode::NotFound))
    }

    #[must_use]
    pub fn models(&self) -> Vec<AiModelDto> {
        let downloading = self.downloading().clone();
        self.registry
            .list()
            .into_iter()
            .map(|ModelStatus { entry, state }| AiModelDto {
                state: if downloading.contains(&entry.id) {
                    AiModelStateDto::Downloading
                } else {
                    state_dto(state)
                },
                size_bytes: size_u32(entry.files.iter().map(|f| f.size).sum()),
                precision: [(Precision::Fp32, "fp32"), (Precision::Fp16, "fp16")]
                    .into_iter()
                    .filter(|(p, _)| entry.files.iter().any(|f| f.precision == Some(*p)))
                    .map(|(_, name)| name.to_owned())
                    .collect(),
                licenses: licenses(&entry),
                bundled: entry.files.iter().any(|f| f.bundled),
                attribution: entry.attribution,
                task: entry.task,
                version: entry.version,
                id: entry.id,
            })
            .collect()
    }

    /// Checks an installed model, or asks for consent to download it (REQ-M02-06). Hashes the
    /// files, so call it off the UI thread.
    ///
    /// # Errors
    /// `E_NOT_FOUND`, `E_AI_FAILED{reason}` or `E_MODEL_INTEGRITY`.
    pub fn ensure(&self, model_id: &str) -> Result<AiEnsureResult, IpcError> {
        let ModelStatus { entry, state } = self.status(model_id)?;
        check_allowed(state, model_id)?;
        if state == ModelState::Ready {
            self.registry
                .resolve(model_id, Precision::Fp32)
                .map_err(|e| ipc_error(&e, model_id))?;
        } else {
            self.events.emit(AiEvent::Required(AiModelRequired {
                model_id: entry.id.clone(),
                size_bytes: size_u32(entry.files.iter().map(|f| f.size).sum()),
                license: licenses(&entry),
                attribution: entry.attribution,
                offline: self.fetcher_offline(),
            }));
        }
        Ok(AiEnsureResult {
            state: state_dto(state),
        })
    }

    fn fetcher_offline(&self) -> bool {
        literaw_ai::download::ModelFetcher::is_offline(self.fetcher.as_ref())
    }

    /// Starts a download job and returns at once (REQ-M02-07).
    ///
    /// # Errors
    /// `E_NETWORK_OFF`, `E_NOT_FOUND`, `E_AI_FAILED{reason}` or `E_UNKNOWN` without a thread.
    pub fn download(
        self: &Arc<Self>,
        jobs: &JobRegistry,
        model_id: &str,
    ) -> Result<JobId, IpcError> {
        if self.fetcher_offline() {
            return Err(IpcError::new(ErrorCode::NetworkOff));
        }
        let ModelStatus { entry, state } = self.status(model_id)?;
        check_allowed(state, model_id)?;
        let job = jobs.start(JobKind::Download);
        let job_id = job.id().clone();
        self.downloading().push(entry.id.clone());
        let state = Arc::clone(self);
        std::thread::Builder::new()
            .name("model-download".to_owned())
            .spawn(move || state.run_download(job, entry))
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
        Ok(job_id)
    }

    fn run_download(&self, job: JobHandle, entry: LockEntry) {
        let token = job.token().clone();
        let job = RefCell::new(job);
        let progress = |p: DownloadProgress| {
            #[allow(clippy::cast_precision_loss)] // an estimate in seconds
            let eta = (p.bps > 0).then(|| (p.total.saturating_sub(p.done) / p.bps) as f32);
            job.borrow_mut().progress_detail(
                size_u32(p.done),
                size_u32(p.total),
                eta,
                Some(p.model_id),
            );
        };
        let result = self.downloader.download(&entry.id, &progress, &token);
        let mut active = self.downloading();
        if let Some(i) = active.iter().position(|id| *id == entry.id) {
            active.swap_remove(i);
        }
        drop(active);
        let job = job.into_inner();
        match result {
            Ok(()) => {
                job.done(serde_json::json!({ "modelId": entry.id }));
                self.events.emit(AiEvent::Ready(AiModelReady {
                    model_id: entry.id,
                    version: entry.version,
                }));
            }
            Err(AiError::Cancelled) => job.cancelled(),
            Err(error) => job.fail(ipc_error(&error, &entry.id)),
        }
    }

    /// Removes every downloaded version of a model.
    ///
    /// # Errors
    /// `E_NOT_FOUND`, `E_AI_FAILED{reason:'bundled'}`, `E_INVALID_STATE` while it downloads, or
    /// an I/O error.
    pub fn delete(&self, model_id: &str) -> Result<AiFreed, IpcError> {
        // The id must be in the lock, so it is safe as a path component.
        let ModelStatus { entry, .. } = self.status(model_id)?;
        if entry.files.iter().any(|f| f.bundled) {
            return Err(IpcError::new(ErrorCode::AiFailed).with_param("reason", "bundled"));
        }
        if self.downloading().contains(&entry.id) {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        let dir = self.store_dir().join(&entry.id);
        let freed = dir_size(&dir);
        match fs::remove_dir_all(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_error(&e)),
        }
        let state = state_dto(self.status(model_id)?.state);
        self.events.emit(AiEvent::State(AiModelState {
            model_id: entry.id,
            state,
        }));
        Ok(AiFreed {
            freed_bytes: size_u32(freed),
        })
    }

    /// Installs the models of a `.lrmodels` pack. Nothing in the pack is trusted: ids, versions,
    /// names, sizes and hashes must match the active lock (REQ-M02-10).
    ///
    /// # Errors
    /// `E_INVALID_ARG` for a file that is not a pack or is too large, `E_MODEL_INTEGRITY` for
    /// content the lock does not list, `E_AI_FAILED{reason}` for a gated model, or an I/O error.
    pub fn import_offline(&self, path: &Path) -> Result<AiImported, IpcError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let meta = fs::metadata(path).map_err(|e| io_error(&e))?;
        let named = path.extension().is_some_and(|e| e == "lrmodels");
        if !named || !meta.is_file() || meta.len() > MAX_PACK_BYTES + MAX_MANIFEST_BYTES {
            return Err(IpcError::new(ErrorCode::InvalidArg));
        }
        let file = File::open(path).map_err(|e| io_error(&e))?;
        let mut zip = ZipArchive::new(file).map_err(|_| IpcError::new(ErrorCode::InvalidArg))?;
        let (files, models) = self.check_pack(&mut zip)?;

        let store = self.store_dir();
        let unpack = store.join(format!(
            ".import-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let installed = install(&mut zip, &files, &unpack, store);
        // Best effort: after a success it only holds empty folders.
        let _ = fs::remove_dir_all(&unpack);
        installed?;

        for (model_id, version) in &models {
            if self.status(model_id)?.state == ModelState::Ready {
                self.events.emit(AiEvent::Ready(AiModelReady {
                    model_id: model_id.clone(),
                    version: version.clone(),
                }));
            }
        }
        Ok(AiImported {
            model_ids: models.into_keys().collect(),
        })
    }

    /// The files to extract by entry name `<id>/<version>/<file>`, and the models with versions.
    fn check_pack(&self, zip: &mut ZipArchive<File>) -> Result<Pack, IpcError> {
        let bad = |id: &str| {
            ipc_error(
                &AiError::Integrity {
                    model_id: id.into(),
                },
                id,
            )
        };
        let mut text = String::new();
        zip.by_name(MANIFEST)
            .map_err(|_| bad(""))?
            .take(MAX_MANIFEST_BYTES)
            .read_to_string(&mut text)
            .map_err(|_| bad(""))?;
        let manifest: Manifest = serde_json::from_str(&text).map_err(|_| bad(""))?;
        if manifest.format != 1 || manifest.models.is_empty() {
            return Err(bad(""));
        }
        let mut files = BTreeMap::new();
        let mut models = BTreeMap::new();
        for model in manifest.models {
            let ModelStatus { entry, state } =
                self.status(&model.id).map_err(|_| bad(&model.id))?;
            check_allowed(state, &entry.id)?;
            if entry.version != model.version || model.files.is_empty() {
                return Err(bad(&entry.id));
            }
            for listed in model.files {
                let locked = entry
                    .files
                    .iter()
                    .find(|f| f.name == listed.name && hex(&f.sha256) == listed.sha256)
                    .ok_or_else(|| bad(&entry.id))?;
                let name = format!("{}/{}/{}", entry.id, entry.version, locked.name);
                files.insert(name, locked.clone());
            }
            models.insert(entry.id, entry.version);
        }
        let extra = zip.file_names().any(|n| match n {
            Ok(n) => n != MANIFEST && !n.ends_with('/') && !files.contains_key(n.as_ref()),
            Err(_) => true,
        });
        let size: u64 = files.values().map(|f| f.size).sum();
        if extra || size > MAX_PACK_BYTES {
            return Err(bad(""));
        }
        Ok((files, models))
    }

    /// The adapter AI has to run on after a `gpu.switch` (REQ-M02-25).
    pub fn set_pipeline_adapter(&self, adapter: Option<AiActiveAdapter>) {
        *self
            .pipeline_adapter
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = adapter;
    }

    #[must_use]
    pub fn runtime(&self) -> AiRuntimeDto {
        // shortcut: no feature runs a model yet, so no `InferenceService` exists; report its
        // state from here when the first consumer (SPEC-M03) creates it. It must take
        // `pipeline_adapter` and emit `ai://runtime-changed` when that changes its provider.
        AiRuntimeDto {
            initialized: false,
            provider: None,
            adapter: self
                .pipeline_adapter
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            vram_budget_mb: None,
            loaded: Vec::new(),
            degraded: false,
            health: AiHealth {
                bad_configs: bad_configs(&self.health_path()),
            },
        }
    }

    pub(crate) fn health_path(&self) -> PathBuf {
        self.store_dir().join("ai-health.json")
    }

    /// "Try the GPU again": forgets every broken configuration.
    ///
    /// # Errors
    /// The file exists and cannot be removed.
    pub fn reset_health(&self) -> Result<(), IpcError> {
        match fs::remove_file(self.health_path()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(io_error(&e)),
            _ => Ok(()),
        }
    }

    /// Deletes the cached analysis results (BLK-011).
    ///
    /// # Errors
    /// The cache folder cannot be opened or emptied.
    pub fn purge_cache(&self) -> Result<AiFreed, IpcError> {
        Ok(AiFreed {
            freed_bytes: size_u32(self.purge_cache_bytes()?),
        })
    }

    /// `%LOCALAPPDATA%/LiteRAW`: holds `cache/`, `models/` and `temp/`.
    pub(super) fn data_dir(&self) -> &std::path::Path {
        &self.data_dir
    }

    /// [`Self::purge_cache`] without the 32-bit cap of its DTO.
    pub(super) fn purge_cache_bytes(&self) -> Result<u64, IpcError> {
        self.purge_cache_bytes_at(&self.data_dir.join("cache"))
    }

    /// Purges the AI result cache rooted at `cache_dir`.
    pub(super) fn purge_cache_bytes_at(&self, cache_dir: &Path) -> Result<u64, IpcError> {
        AiResultCache::open(
            cache_dir.join("ai"),
            cache_dir.join("index.db"),
            self.cache_max_bytes(),
        )
        .and_then(|c| c.purge_all())
        .map_err(|e| ipc_error(&e, ""))
    }
}

/// GPUs that can run AI.
// shortcut: the lock blocklist is private to `literaw-ai`, so only software adapters show as
// blocked; add an accessor on `ModelRegistry` when the settings page needs the reason.
#[must_use]
pub fn adapters() -> Vec<AiAdapterDto> {
    dxgi::adapters()
        .into_iter()
        .map(|a| AiAdapterDto {
            luid_hash: a.luid_hash(),
            vram_mb: a.dedicated_vram_mb,
            integrated: a.is_integrated,
            blocked: a.is_software,
            block_reason: a.is_software.then(|| "software".to_owned()),
            name: a.name,
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    models: Vec<ManifestModel>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestModel {
    id: String,
    version: String,
    files: Vec<ManifestFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestFile {
    name: String,
    sha256: String,
}

type Pack = (BTreeMap<String, LockFile>, BTreeMap<String, String>);

/// Extracts and checks every file before the first one is moved into the store. Paths come from
/// the lock, never from the zip, so an entry cannot escape the folder.
fn install(
    zip: &mut ZipArchive<File>,
    files: &BTreeMap<String, LockFile>,
    unpack: &Path,
    store: &Path,
) -> Result<(), IpcError> {
    for (name, locked) in files {
        let model_id = name.split('/').next().unwrap_or_default();
        let bad = || {
            let error = AiError::Integrity {
                model_id: model_id.to_owned(),
            };
            ipc_error(&error, model_id)
        };
        let target = unpack.join(name);
        fs::create_dir_all(target.parent().unwrap_or(unpack)).map_err(|e| io_error(&e))?;
        let mut source = zip.by_name(name).map_err(|_| bad())?.take(locked.size + 1);
        let mut out = File::create(&target).map_err(|e| io_error(&e))?;
        let mut hasher = Sha256::new();
        let mut size = 0;
        let mut buf = vec![0; 256 * 1024];
        loop {
            let read = source.read(&mut buf).map_err(|_| bad())?;
            if read == 0 {
                break;
            }
            hasher.update(&buf[..read]);
            out.write_all(&buf[..read]).map_err(|e| io_error(&e))?;
            size += read as u64;
        }
        let hash: [u8; 32] = hasher.finalize().into();
        if size != locked.size || hash != locked.sha256 {
            return Err(bad());
        }
        out.sync_all().map_err(|e| io_error(&e))?;
    }
    for name in files.keys() {
        let target = store.join(name);
        fs::create_dir_all(target.parent().unwrap_or(store)).map_err(|e| io_error(&e))?;
        fs::rename(unpack.join(name), target).map_err(|e| io_error(&e))?;
    }
    Ok(())
}

/// The single `AiError` -> `IpcError` mapping (`ipc-ai.md` §3). Never carries a path.
#[must_use]
pub fn ipc_error(error: &AiError, model_id: &str) -> IpcError {
    let code = ErrorCode::ALL
        .iter()
        .copied()
        .find(|c| c.as_str() == error.code())
        .unwrap_or(ErrorCode::Unknown);
    let mut out = IpcError::new(code);
    if let Some(reason) = error.reason() {
        out = out.with_param("reason", reason);
    }
    match error {
        AiError::ModelRequired {
            model_id,
            size_bytes,
        } => out
            .with_param("modelId", model_id.as_str())
            .with_param("sizeMb", f64::from(size_u32(size_bytes.div_ceil(1 << 20)))),
        _ if !model_id.is_empty() => out.with_param("modelId", model_id),
        _ => out,
    }
}

fn io_error(error: &io::Error) -> IpcError {
    IpcError::new(match error.kind() {
        io::ErrorKind::NotFound => ErrorCode::NotFound,
        io::ErrorKind::PermissionDenied => ErrorCode::Permission,
        _ => ErrorCode::Unknown,
    })
}

fn check_allowed(state: ModelState, model_id: &str) -> Result<(), IpcError> {
    let reason = match state {
        ModelState::Revoked => "revoked",
        ModelState::Blocked => "license_gate",
        ModelState::Absent | ModelState::Ready | ModelState::Update => return Ok(()),
    };
    Err(IpcError::new(ErrorCode::AiFailed)
        .with_param("reason", reason)
        .with_param("modelId", model_id))
}

fn state_dto(state: ModelState) -> AiModelStateDto {
    match state {
        ModelState::Absent => AiModelStateDto::Absent,
        ModelState::Ready => AiModelStateDto::Ready,
        ModelState::Update => AiModelStateDto::Update,
        ModelState::Revoked => AiModelStateDto::Revoked,
        ModelState::Blocked => AiModelStateDto::Blocked,
    }
}

fn licenses(entry: &LockEntry) -> AiLicenses {
    let id = |l: &Option<License>| l.as_ref().map(|l| l.id.clone());
    AiLicenses {
        code: id(&entry.licenses.code),
        weights: id(&entry.licenses.weights),
        dataset: id(&entry.licenses.dataset),
    }
}

/// The wire has no 64-bit integers; models stay far below 4 GiB (NFR-021).
fn size_u32(bytes: u64) -> u32 {
    u32::try_from(bytes).unwrap_or(u32::MAX)
}

fn hex(bytes: &[u8; 32]) -> String {
    format!(
        "{:032x}{:032x}",
        u128_be(&bytes[..16]),
        u128_be(&bytes[16..])
    )
}

fn u128_be(half: &[u8]) -> u128 {
    half.iter().fold(0, |acc, b| (acc << 8) | u128::from(*b))
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

fn bad_configs(path: &Path) -> u32 {
    let document = fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let bad = document
        .as_ref()
        .and_then(|d| d["entries"].as_array())
        .map_or(0, |entries| {
            entries.iter().filter(|e| e["status"] == "bad").count()
        });
    u32::try_from(bad).unwrap_or(u32::MAX)
}

type State<'a> = tauri::State<'a, Arc<AiState>>;

/// Runs `f` with the AI state off the UI thread (Hiến chương 3.4).
async fn with_state<T: Send + 'static>(
    state: State<'_>,
    f: impl FnOnce(Arc<AiState>) -> Result<T, IpcError> + Send + 'static,
) -> Result<T, IpcError> {
    let state = Arc::clone(&state);
    blocking(move || f(state)).await
}

/// Models of the active lock.
///
/// # Errors
/// `E_UNKNOWN` if the worker dies.
#[tauri::command]
pub async fn ai_models_list(state: State<'_>) -> Result<Vec<AiModelDto>, IpcError> {
    with_state(state, |s| Ok(s.models())).await
}

/// See [`AiState::ensure`].
///
/// # Errors
/// As [`AiState::ensure`].
#[tauri::command]
pub async fn ai_model_ensure(
    state: State<'_>,
    model_id: String,
) -> Result<AiEnsureResult, IpcError> {
    with_state(state, move |s| s.ensure(&model_id)).await
}

/// Starts a download; cancel it with `job_cancel`.
///
/// # Errors
/// As [`AiState::download`].
#[tauri::command]
pub async fn ai_model_download(
    state: State<'_>,
    jobs: tauri::State<'_, JobRegistry>,
    model_id: String,
) -> Result<JobId, IpcError> {
    let jobs = jobs.inner().clone();
    with_state(state, move |s| s.download(&jobs, &model_id)).await
}

/// See [`AiState::delete`].
///
/// # Errors
/// As [`AiState::delete`].
#[tauri::command]
pub async fn ai_model_delete(state: State<'_>, model_id: String) -> Result<AiFreed, IpcError> {
    with_state(state, move |s| s.delete(&model_id)).await
}

/// See [`AiState::import_offline`].
///
/// # Errors
/// As [`AiState::import_offline`].
#[tauri::command]
pub async fn ai_model_import_offline(
    state: State<'_>,
    path: String,
) -> Result<AiImported, IpcError> {
    with_state(state, move |s| s.import_offline(Path::new(&path))).await
}

/// See [`AiState::runtime`].
///
/// # Errors
/// `E_UNKNOWN` if the worker dies.
#[tauri::command]
pub async fn ai_get_runtime(state: State<'_>) -> Result<AiRuntimeDto, IpcError> {
    with_state(state, |s| Ok(s.runtime())).await
}

/// See [`adapters`].
///
/// # Errors
/// `E_UNKNOWN` if the worker dies.
#[tauri::command]
pub async fn ai_list_adapters() -> Result<Vec<AiAdapterDto>, IpcError> {
    blocking(|| Ok(adapters())).await
}

/// See [`AiState::reset_health`].
///
/// # Errors
/// As [`AiState::reset_health`].
#[tauri::command]
pub async fn ai_reset_health(state: State<'_>) -> Result<(), IpcError> {
    with_state(state, |s| s.reset_health()).await
}

/// See [`AiState::purge_cache`].
///
/// # Errors
/// As [`AiState::purge_cache`].
#[tauri::command]
pub async fn ai_cache_purge(state: State<'_>) -> Result<AiFreed, IpcError> {
    with_state(state, |s| s.purge_cache()).await
}
