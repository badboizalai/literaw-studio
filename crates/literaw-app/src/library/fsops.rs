//! Folder removal and face-data cleanup hook (SPEC-U02 REQ-U02-30, AC-U02-25, CHG-008).
//!
//! Removing a folder from the library clears its `last_opened` entry so it disappears from
//! `list_folders()` without touching cached thumbnails, sidecars, or original image files.
//! When the `batch-face-group` feature flag is enabled (off in v1 per CHG-0065), the hook
//! delegates to U08's `face_data_delete{folderId}` to purge embeddings, face crops, group
//! labels, and consent for that folder from `faces.db`. When the flag is disabled, the hook
//! is never called so `faces.db` is never opened or created.

use std::sync::Arc;

use rusqlite::OptionalExtension;

use crate::ipc::error::IpcError;
use crate::library::{Library, db_error, not_found};

/// Host-side seam for SPEC-U08 `face_data_delete{folderId}` (REQ-U02-30, AC-U02-25).
pub trait FaceDataDeleter: Send + Sync {
    /// Deletes face-grouping records (embeddings, crops, labels, consent) for `folder_id`
    /// and returns the number of deleted records.
    ///
    /// # Errors
    /// Returns an `IpcError` without any file path (REQ-U02-26).
    fn face_data_delete(&self, folder_id: &str) -> Result<u32, IpcError>;
}

/// Result of removing a folder from the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveFolderResult {
    pub folder_id: String,
    pub face_records_deleted: u32,
}

pub(crate) struct FaceDataHook {
    pub enabled: bool,
    pub deleter: Arc<dyn FaceDataDeleter>,
}

impl Library {
    /// Configures the optional `batch-face-group` face-data cleanup hook.
    ///
    /// In v1 (CHG-0065), `batch_face_group_enabled` is `false` so `face_data_delete` is never
    /// invoked and `faces.db` is never created.
    #[must_use]
    pub fn with_face_data_deleter(
        mut self,
        batch_face_group_enabled: bool,
        deleter: Arc<dyn FaceDataDeleter>,
    ) -> Self {
        self.face_data = Some(Arc::new(FaceDataHook {
            enabled: batch_face_group_enabled,
            deleter,
        }));
        self
    }

    /// Removes `folder_id` from the library's folder list without touching cached thumbnails,
    /// sidecars, or original image files, and invokes `face_data_delete{folderId}` when the
    /// `batch-face-group` flag is enabled (REQ-U02-30, AC-U02-25).
    ///
    /// # Errors
    /// `E_NOT_FOUND` if `folder_id` is not in the index; `E_UNKNOWN` on index failure; or any
    /// error returned by `face_data_delete`.
    pub fn remove_folder(&self, folder_id: &str) -> Result<RemoveFolderResult, IpcError> {
        let id = folder_id.to_owned();
        let exists = self
            .index
            .read(move |c| {
                c.query_row("SELECT 1 FROM folders WHERE id = ?1", [id], |r| {
                    r.get::<_, i64>(0)
                })
                .optional()
            })
            .map_err(|e| db_error(&e))?
            .is_some();
        if !exists {
            return Err(not_found("folder"));
        }

        let id = folder_id.to_owned();
        self.index
            .write(move |c| c.execute("UPDATE folders SET last_opened = NULL WHERE id = ?1", [id]))
            .map_err(|e| db_error(&e))?;

        let face_records_deleted = match &self.face_data {
            Some(hook) if hook.enabled => hook.deleter.face_data_delete(folder_id)?,
            _ => 0,
        };

        Ok(RemoveFolderResult {
            folder_id: folder_id.to_owned(),
            face_records_deleted,
        })
    }
}
