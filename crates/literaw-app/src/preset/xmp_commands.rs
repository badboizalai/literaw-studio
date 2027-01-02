//! `.xmp` preset import IPC (SPEC-L02 T-L02-05).
//! Mapping lives in [`literaw_preset::xmp`]; files are only read, never written next to.

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::{IpcResult, ipc_guard, ipc_guard_with_request};
use crate::ipc::jobs::{JobHandle, JobId, JobKind, JobRegistry};
use crate::preset::library_commands::{blocking, map_err};
use literaw_core::error::CoreError;
use literaw_preset::xmp::{
    BatchImportDoneSummary, BatchImportItem, BatchImportResult, BatchItemStatus, DuplicatePolicy,
    ImportReport, PresetImportXmpResponse, XMP_MAX_BYTES, XmpDoc, XmpImportError, XmpImportStatus,
    XmpValue, map_xmp, parse_xmp_with_hint,
};
use literaw_preset::{ImportSave, PresetLibrary, import_folder};
use std::collections::VecDeque;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::State;

const EXTENSIONS: [&str; 4] = ["xmp", "lrtemplate", "dcp", "dcpx"];
const MAX_BATCH_FILES: usize = 10_000;
const MAX_FOLDER_DEPTH: usize = 8;
const KEPT_RESULTS: usize = 8;

/// Per-file results of the latest finished batches, kept out of the 16 KB `job://done` event.
#[derive(Debug, Clone, Default)]
pub struct XmpBatchResults(Arc<Mutex<VecDeque<(JobId, BatchImportResult)>>>);

impl XmpBatchResults {
    fn insert(&self, id: JobId, result: BatchImportResult) {
        let mut results = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if results.len() >= KEPT_RESULTS {
            results.pop_front();
        }
        results.push_back((id, result));
    }

    fn get(&self, id: &JobId) -> Option<BatchImportResult> {
        let results = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        results
            .iter()
            .find(|(kept, _)| kept == id)
            .map(|(_, result)| result.clone())
    }
}

fn extension_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

fn io_error(error: io::Error) -> IpcError {
    if error.kind() == io::ErrorKind::NotFound {
        IpcError::new(ErrorCode::NotFound)
    } else {
        IpcError::from(CoreError::Io(error))
    }
}

/// Reads one byte past the parser limit, so an oversized file is reported as such.
fn read_source(path: &Path) -> Result<Vec<u8>, IpcError> {
    if !extension_supported(path) {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "extension"));
    }
    // A pipe or device would block the read.
    if !fs::metadata(path).map_err(io_error)?.is_file() {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "not_file"));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(io_error)?
        .take(XMP_MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    Ok(bytes)
}

/// `crs:Group` of the document: `vi`, then `x-default`, then the first non-empty entry.
fn group_folder(doc: &XmpDoc) -> Option<String> {
    let group = match doc.normalized().get("Group")? {
        XmpValue::Text(text) => text,
        XmpValue::Alt(entries) => ["vi", "x-default"]
            .into_iter()
            .find_map(|lang| {
                entries
                    .iter()
                    .find(|(key, value)| key.as_deref() == Some(lang) && !value.is_empty())
            })
            .or_else(|| entries.iter().find(|(_, value)| !value.is_empty()))
            .map(|(_, value)| value)?,
        XmpValue::Seq(_) | XmpValue::Struct(_) => return None,
    };
    import_folder(group)
}

fn import_one(
    library: &PresetLibrary,
    path: &Path,
    on_duplicate: DuplicatePolicy,
) -> Result<PresetImportXmpResponse, IpcError> {
    let bytes = read_source(path)?;
    let file_name = file_name(path);
    let doc = parse_xmp_with_hint(&bytes, Some(&file_name)).map_err(|e| map_err(e.into()))?;
    let mapped = map_xmp(&doc, &file_name).map_err(|e| match e {
        XmpImportError::Preset(e) => map_err(e.into()),
        XmpImportError::Map(_) | XmpImportError::Serialize(_) => IpcError::new(ErrorCode::Unknown),
    })?;
    let mut response = PresetImportXmpResponse {
        status: XmpImportStatus::NoMappedSettings,
        preset_id: None,
        existing_preset_id: None,
        report: mapped.report,
    };
    if let Some(preset) = mapped.preset {
        let folder = group_folder(&doc);
        match library
            .save_imported(preset, folder.as_deref(), on_duplicate)
            .map_err(map_err)?
        {
            ImportSave::Saved(id) => {
                response.status = XmpImportStatus::Imported;
                response.preset_id = Some(id);
            }
            ImportSave::Duplicate(id) => {
                response.status = XmpImportStatus::Duplicate;
                response.existing_preset_id = Some(id);
            }
        }
    }
    Ok(response)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn error_key(error: &IpcError) -> String {
    match error.params.as_ref().and_then(|p| p.get("reason")) {
        Some(crate::ipc::error::ParamValue::Str(reason)) if reason.starts_with("xmp_") => {
            let reason = match reason.as_str() {
                "xmp_doctype" => "unsafe_xml",
                other => other.trim_start_matches("xmp_"),
            };
            format!("common.xmp_import.error.{reason}")
        }
        _ => error.message_key.clone(),
    }
}

/// Replaces each folder by the preset files under it; symlinks inside a folder are skipped.
fn expand(paths: Vec<String>) -> Result<Vec<PathBuf>, IpcError> {
    let too_many = || IpcError::new(ErrorCode::InvalidArg).with_param("path", "too_many_files");
    let mut files = Vec::new();
    for path in paths.into_iter().map(PathBuf::from) {
        if !path.is_dir() {
            files.push(path);
            continue;
        }
        let mut folders = vec![(path, 0)];
        while let Some((folder, depth)) = folders.pop() {
            // An unreadable subfolder must not stop the rest of the batch.
            let Ok(entries) = fs::read_dir(folder) else {
                continue;
            };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(fs::DirEntry::file_name);
            for entry in entries {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() && depth < MAX_FOLDER_DEPTH {
                    folders.push((entry.path(), depth + 1));
                } else if kind.is_file() && extension_supported(&entry.path()) {
                    files.push(entry.path());
                    if files.len() > MAX_BATCH_FILES {
                        return Err(too_many());
                    }
                }
            }
        }
    }
    if files.is_empty() {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "empty"));
    }
    if files.len() > MAX_BATCH_FILES {
        return Err(too_many());
    }
    Ok(files)
}

fn batch_item(
    file_name: String,
    status: BatchItemStatus,
    preset_id: Option<String>,
    report: Option<ImportReport>,
) -> BatchImportItem {
    BatchImportItem {
        file_name,
        status,
        preset_id,
        error_key: None,
        report,
    }
}

#[allow(clippy::cast_precision_loss)] // at most MAX_BATCH_FILES items
fn run_batch(
    library: &PresetLibrary,
    results: &XmpBatchResults,
    mut job: JobHandle,
    files: &[PathBuf],
    on_duplicate: DuplicatePolicy,
) {
    let total = u32::try_from(files.len()).unwrap_or(u32::MAX);
    let mut summary = BatchImportDoneSummary {
        ok: 0,
        duplicates: 0,
        failed: 0,
        mean_coverage: 0.0,
    };
    let (mut coverage, mut reports) = (0.0_f32, 0_u32);
    let mut items = Vec::with_capacity(files.len());
    let mut cancelled = false;
    for (done, path) in (1..).zip(files) {
        let name = file_name(path);
        // Files left after a cancel are listed too, so the user sees what was not imported.
        cancelled |= job.token().is_cancelled();
        let outcome = if cancelled {
            Err(IpcError::new(ErrorCode::Cancelled))
        } else {
            import_one(library, path, on_duplicate)
        };
        items.push(match outcome {
            Ok(response) => {
                coverage += response.report.coverage;
                reports += 1;
                let (status, count) = match response.status {
                    XmpImportStatus::Imported => (BatchItemStatus::Imported, &mut summary.ok),
                    XmpImportStatus::Duplicate => {
                        (BatchItemStatus::Duplicate, &mut summary.duplicates)
                    }
                    XmpImportStatus::NoMappedSettings => {
                        (BatchItemStatus::NoMappedSettings, &mut summary.failed)
                    }
                };
                *count += 1;
                let id = response.preset_id.or(response.existing_preset_id);
                batch_item(name, status, id, Some(response.report))
            }
            Err(error) => {
                summary.failed += 1;
                BatchImportItem {
                    error_key: Some(error_key(&error)),
                    ..batch_item(name, BatchItemStatus::Failed, None, None)
                }
            }
        });
        if !cancelled {
            job.progress(done, total);
        }
    }
    if reports > 0 {
        summary.mean_coverage = coverage / reports as f32;
    }
    let payload = serde_json::to_value(&summary);
    results.insert(job.id().clone(), BatchImportResult { summary, items });
    if cancelled {
        job.cancelled();
    } else {
        match payload {
            Ok(payload) => job.done(payload),
            Err(_) => job.fail(IpcError::new(ErrorCode::Unknown)),
        }
    }
}

/// Imports one `.xmp` preset (REQ-L02-19, REQ-L02-21). `onDuplicate` defaults to `ask`.
///
/// # Errors
/// `E_INVALID_ARG`, `E_NOT_FOUND`, `E_PRESET_INVALID`, `E_PERMISSION`, or I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_import_xmp(
    library: State<'_, Arc<PresetLibrary>>,
    path: String,
    on_duplicate: Option<DuplicatePolicy>,
) -> IpcResult<PresetImportXmpResponse> {
    let library = Arc::clone(library.inner());
    let key = path.clone();
    ipc_guard_with_request("preset_import_xmp", &key, move || {
        blocking(move || import_one(&library, Path::new(&path), on_duplicate.unwrap_or_default()))
    })
    .await
}

/// Imports files and folders as a cancellable `preset.import_xmp` job (REQ-L02-20).
///
/// # Errors
/// `E_INVALID_ARG` when there is nothing to import or too much of it.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_import_xmp_batch(
    library: State<'_, Arc<PresetLibrary>>,
    jobs: State<'_, JobRegistry>,
    results: State<'_, XmpBatchResults>,
    paths: Vec<String>,
    on_duplicate: Option<DuplicatePolicy>,
) -> IpcResult<JobId> {
    let library = Arc::clone(library.inner());
    let jobs = jobs.inner().clone();
    let results = results.inner().clone();
    ipc_guard("preset_import_xmp_batch", move || async move {
        let files = blocking(move || expand(paths)).await?;
        let job = jobs.start(JobKind::PresetImportXmp);
        let id = job.id().clone();
        tauri::async_runtime::spawn_blocking(move || {
            run_batch(
                &library,
                &results,
                job,
                &files,
                on_duplicate.unwrap_or_default(),
            );
        });
        Ok::<_, IpcError>(id)
    })
    .await
}

/// Per-file results of a finished or cancelled batch.
///
/// # Errors
/// `E_NOT_FOUND` while the job runs, or once newer batches have pushed it out.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_import_xmp_batch_result(
    results: State<'_, XmpBatchResults>,
    job_id: JobId,
) -> IpcResult<BatchImportResult> {
    let results = results.inner().clone();
    ipc_guard("preset_import_xmp_batch_result", move || async move {
        results
            .get(&job_id)
            .ok_or_else(|| IpcError::new(ErrorCode::NotFound))
    })
    .await
}
