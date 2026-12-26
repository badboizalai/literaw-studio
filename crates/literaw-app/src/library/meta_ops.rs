//! Rating/flag/label (REQ-U02-12): index.db first, then sidecar `meta` in the background.
//! A sidecar that cannot be written stays queued and is retried on the next change or refresh.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use literaw_core::params::SourceKind;
use literaw_io::library::probe;
use literaw_io::sidecar::{self, SidecarWriter, SourceInfo};
use literaw_raw::hash::fast_hash_file;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::undo::LibraryOp;
use super::{ColorLabel, Flag, LibChangeReason, Library, db_error, invalid};
use crate::ipc::error::IpcError;

/// Longest wait for a pending write of the same image.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaPatch {
    /// 0..=5.
    Rating(u8),
    Flag(Option<Flag>),
    Label(Option<ColorLabel>),
}

impl MetaPatch {
    /// The `library.undo.*` suffix.
    const fn name(self) -> &'static str {
        match self {
            Self::Rating(_) => "rating",
            Self::Flag(_) => "flag",
            Self::Label(_) => "label",
        }
    }
}

/// Response of `lib_set_rating|flag|label`.
#[derive(Debug, Clone, Copy, Serialize, Type)]
pub struct LibUpdated {
    pub updated: u32,
}

/// Sidecars that could not be written; the index keeps the values (plan §2.4).
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "lib://sidecar-error")]
#[serde(rename_all = "camelCase")]
pub struct LibSidecarError {
    pub message_key: String,
    pub failed: u32,
}

/// Fields still to be written to one sidecar; `None` leaves a field alone.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[allow(clippy::option_option)] // `Some(None)` removes the value.
struct Pending {
    rating: Option<u8>,
    flag: Option<Option<Flag>>,
    label: Option<Option<ColorLabel>>,
}

#[derive(Debug, Clone)]
struct Target {
    id: String,
    kind: SourceKind,
    edit: Pending,
}

/// Sidecar queue of one [`Library`].
// shortcut: held in memory, lost if the app exits while a folder is unwritable; persist in
// index.db if users report it.
#[derive(Default)]
pub(super) struct MetaSync {
    writer: OnceLock<Arc<SidecarWriter>>,
    pending: Mutex<HashMap<PathBuf, Target>>,
    /// One sync at a time, so an older value never lands after a newer one.
    running: Mutex<()>,
}

/// One row changed by [`Library::apply`].
struct Changed {
    id: String,
    folder: String,
    path: PathBuf,
    kind: SourceKind,
    before: MetaPatch,
}

struct MetaOp {
    before: Vec<(String, MetaPatch)>,
    after: MetaPatch,
}

impl LibraryOp for MetaOp {
    fn name(&self) -> &'static str {
        self.after.name()
    }
    fn undo(&mut self, library: &Library) -> Result<(), IpcError> {
        library.apply(self.before.clone())?;
        library.sync_later();
        Ok(())
    }
    fn redo(&mut self, library: &Library) -> Result<(), IpcError> {
        let after = self.after;
        library.apply(
            self.before
                .iter()
                .map(|(id, _)| (id.clone(), after))
                .collect(),
        )?;
        library.sync_later();
        Ok(())
    }
}

fn flag_text(flag: Flag) -> &'static str {
    match flag {
        Flag::Pick => "pick",
        Flag::Reject => "reject",
    }
}

fn label_text(label: ColorLabel) -> &'static str {
    match label {
        ColorLabel::Red => "red",
        ColorLabel::Yellow => "yellow",
        ColorLabel::Green => "green",
        ColorLabel::Blue => "blue",
        ColorLabel::Purple => "purple",
    }
}

fn sidecar_flag(flag: Flag) -> sidecar::Flag {
    match flag {
        Flag::Pick => sidecar::Flag::Pick,
        Flag::Reject => sidecar::Flag::Reject,
    }
}

fn sidecar_label(label: ColorLabel) -> sidecar::ColorLabel {
    match label {
        ColorLabel::Red => sidecar::ColorLabel::Red,
        ColorLabel::Yellow => sidecar::ColorLabel::Yellow,
        ColorLabel::Green => sidecar::ColorLabel::Green,
        ColorLabel::Blue => sidecar::ColorLabel::Blue,
        ColorLabel::Purple => sidecar::ColorLabel::Purple,
    }
}

/// The row of `id` with the old value of the field `patch` changes.
fn read_row(c: &Connection, id: &str, patch: MetaPatch) -> rusqlite::Result<Option<Changed>> {
    c.query_row(
        "SELECT i.folder_id, f.path, i.filename, i.kind, i.rating, i.flag, i.color_label
         FROM images i JOIN folders f ON f.id = i.folder_id WHERE i.id = ?1",
        [id],
        |r| {
            let dir: String = r.get(1)?;
            let name: String = r.get(2)?;
            let kind: String = r.get(3)?;
            let flag: Option<String> = r.get(5)?;
            let label: Option<String> = r.get(6)?;
            let before = match patch {
                MetaPatch::Rating(_) => MetaPatch::Rating(r.get(4)?),
                MetaPatch::Flag(_) => MetaPatch::Flag(flag.map(|f| {
                    if f == "pick" {
                        Flag::Pick
                    } else {
                        Flag::Reject
                    }
                })),
                MetaPatch::Label(_) => MetaPatch::Label(label.map(|l| match l.as_str() {
                    "red" => ColorLabel::Red,
                    "yellow" => ColorLabel::Yellow,
                    "green" => ColorLabel::Green,
                    "blue" => ColorLabel::Blue,
                    _ => ColorLabel::Purple,
                })),
            };
            Ok(Changed {
                id: id.to_owned(),
                folder: r.get(0)?,
                path: PathBuf::from(dir).join(name),
                kind: if kind == "raw" {
                    SourceKind::Raw
                } else {
                    SourceKind::Rgb
                },
                before,
            })
        },
    )
    .optional()
}

/// Writes one sidecar; `false` if it has to be tried again.
fn write(writer: &SidecarWriter, image: &Path, target: &Target) -> bool {
    // Without the image (drive gone) `update_meta` would build a fresh document that the
    // writer's retry could later put over the real one.
    if image.parent().is_none_or(|dir| probe(dir).is_err()) {
        return false;
    }
    let (Ok(meta), Ok(hash)) = (std::fs::metadata(image), fast_hash_file(image)) else {
        return false;
    };
    let Some(filename) = image.file_name() else {
        return false;
    };
    let source = SourceInfo {
        filename: filename.to_string_lossy().into_owned(),
        size: meta.len(),
        fast_hash: hash.0,
        kind: target.kind,
        camera: None,
        orientation: None,
        extra: serde_json::Map::new(),
    };
    let edit = target.edit;
    // Pending Develop edits go to disk first, `update_meta` reads from there.
    let written = writer.flush(image, FLUSH_TIMEOUT).and_then(|_| {
        sidecar::update_meta(writer, image, &source, |meta| {
            if let Some(rating) = edit.rating {
                meta.rating = Some(rating);
            }
            if let Some(flag) = edit.flag {
                meta.flag = flag.map(sidecar_flag);
            }
            if let Some(label) = edit.label {
                meta.color_label = label.map(sidecar_label);
            }
        })
    });
    if let Err(e) = &written {
        // `SidecarError` carries no path.
        tracing::warn!(error = %e, "rating/flag/label not written yet");
    }
    written.is_ok()
}

impl Library {
    /// Updates the index in one transaction and returns; sidecars follow in the background.
    /// Unknown ids are skipped.
    ///
    /// # Errors
    /// `E_INVALID_ARG` for a rating above 5, `E_UNKNOWN` if the index fails.
    pub fn set_meta(
        &self,
        writer: &Arc<SidecarWriter>,
        ids: &[String],
        patch: MetaPatch,
    ) -> Result<LibUpdated, IpcError> {
        if matches!(patch, MetaPatch::Rating(r) if r > 5) {
            return Err(invalid("rating"));
        }
        self.meta.writer.get_or_init(|| writer.clone());
        let before = self.apply(ids.iter().map(|id| (id.clone(), patch)).collect())?;
        let updated = u32::try_from(before.len()).unwrap_or(u32::MAX);
        if updated > 0 {
            self.record(MetaOp {
                before,
                after: patch,
            });
            self.sync_later();
        }
        Ok(LibUpdated { updated })
    }

    /// Writes the index, queues the sidecars and announces the change. Returns the old values.
    fn apply(&self, edits: Vec<(String, MetaPatch)>) -> Result<Vec<(String, MetaPatch)>, IpcError> {
        let applied = edits.clone();
        let rows = self
            .index
            .write(move |c| {
                let tx = c.transaction()?;
                let mut rows = Vec::new();
                for (id, patch) in applied {
                    let row = read_row(&tx, &id, patch)?;
                    let Some(row) = row else { continue };
                    match patch {
                        MetaPatch::Rating(rating) => tx.execute(
                            "UPDATE images SET rating = ?2 WHERE id = ?1",
                            params![id, rating],
                        ),
                        MetaPatch::Flag(flag) => tx.execute(
                            "UPDATE images SET flag = ?2 WHERE id = ?1",
                            params![id, flag.map(flag_text)],
                        ),
                        MetaPatch::Label(label) => tx.execute(
                            "UPDATE images SET color_label = ?2 WHERE id = ?1",
                            params![id, label.map(label_text)],
                        ),
                    }?;
                    rows.push(row);
                }
                tx.commit()?;
                Ok(rows)
            })
            .map_err(|e| db_error(&e))?;

        let patches: HashMap<String, MetaPatch> = edits.into_iter().collect();
        let mut folders: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut before = Vec::with_capacity(rows.len());
        let mut pending = self
            .meta
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for row in rows {
            let target = pending.entry(row.path).or_insert_with(|| Target {
                id: row.id.clone(),
                kind: row.kind,
                edit: Pending::default(),
            });
            match patches.get(&row.id) {
                Some(&MetaPatch::Rating(r)) => target.edit.rating = Some(r),
                Some(&MetaPatch::Flag(f)) => target.edit.flag = Some(f),
                Some(&MetaPatch::Label(l)) => target.edit.label = Some(l),
                None => {}
            }
            folders.entry(row.folder).or_default().push(row.id.clone());
            before.push((row.id, row.before));
        }
        drop(pending);
        for (folder, ids) in folders {
            self.emit_changed(&folder, LibChangeReason::Meta, ids);
        }
        Ok(before)
    }

    /// [`Self::sync_sidecars`] on its own thread.
    pub(super) fn sync_later(&self) {
        let library = self.clone();
        let spawned = std::thread::Builder::new()
            .name("library-meta".into())
            .spawn(move || library.sync_sidecars());
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "sidecar sync not started; retried on the next change");
        }
    }

    /// Writes every queued sidecar and reports the ones that failed. Blocks.
    pub fn sync_sidecars(&self) {
        let Some(writer) = self.meta.writer.get() else {
            return;
        };
        let _one = self
            .meta
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let queued: Vec<(PathBuf, Target)> = self
            .meta
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(path, target)| (path.clone(), target.clone()))
            .collect();
        let mut failed = 0;
        for (path, target) in queued {
            if !write(writer, &path, &target) {
                failed += 1;
                continue;
            }
            let mut pending = self
                .meta
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // A change made during the write stays queued.
            if pending.get(&path).is_some_and(|t| t.edit == target.edit) {
                pending.remove(&path);
            }
            drop(pending);
            let id = target.id;
            let marked = self
                .index
                .write(move |c| c.execute("UPDATE images SET has_sidecar = 1 WHERE id = ?1", [id]));
            if let Err(e) = marked {
                db_error(&e);
            }
        }
        if failed > 0 {
            self.sink.sidecar_error(LibSidecarError {
                message_key: "common.error.sidecar_write".to_owned(),
                failed,
            });
        }
    }
}
