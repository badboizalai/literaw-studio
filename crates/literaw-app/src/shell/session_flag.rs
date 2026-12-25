//! Session flag persisted in `settings.ui.session` for crash recovery (SPEC-U01 REQ-U01-24).
//!
//! Stores only opaque `imageId`s (never filenames or paths) and writes atomically like settings.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Maximum number of open image IDs stored in `settings.ui.session.open_images`
/// (matches `contracts/ui-state.schema.json` `maxItems: 3`).
pub const MAX_OPEN_IMAGES: usize = 3;

#[derive(Debug, thiserror::Error)]
pub enum SessionFlagError {
    #[error("session flag i/o: {0}")]
    Io(#[from] io::Error),
    #[error("session flag json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid image_id: must be an opaque id, not a filename or path")]
    InvalidImageId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionModule {
    Library,
    Edit,
    Retouch,
    Effects,
    Export,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionFlag {
    pub clean_exit: bool,
    pub open_images: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module: Option<SessionModule>,
}

impl Default for SessionFlag {
    fn default() -> Self {
        Self {
            clean_exit: true,
            open_images: Vec::new(),
            module: None,
        }
    }
}

impl SessionFlag {
    /// Returns `true` when the previous run ended uncleanly with at least one open image.
    #[must_use]
    pub fn needs_restore(&self) -> bool {
        !self.clean_exit && !self.open_images.is_empty()
    }
}

/// Manages `settings.ui.session` on disk with atomic writes, preserving all other settings fields.
#[derive(Debug)]
pub struct SessionFlagStore {
    settings_path: PathBuf,
    flag: SessionFlag,
}

impl SessionFlagStore {
    /// Opens the session flag store backed by `settings_path` (e.g. `settings.json`).
    /// A missing file yields the default clean state.
    ///
    /// # Errors
    /// Returns an error if the file exists but cannot be read or parsed as JSON.
    pub fn open(settings_path: impl Into<PathBuf>) -> Result<Self, SessionFlagError> {
        let settings_path = settings_path.into();
        let flag = read_flag(&settings_path)?;
        Ok(Self {
            settings_path,
            flag,
        })
    }

    #[must_use]
    pub fn flag(&self) -> &SessionFlag {
        &self.flag
    }

    /// Returns the pending restore state if the previous run ended uncleanly with open images.
    #[must_use]
    pub fn pending_restore(&self) -> Option<&SessionFlag> {
        self.flag.needs_restore().then_some(&self.flag)
    }

    /// Records an opened image (`dev_open_image`), marking the session active (`clean_exit = false`).
    ///
    /// # Errors
    /// Returns [`SessionFlagError::InvalidImageId`] if `image_id` is empty or looks like a path,
    /// or an I/O / JSON error if persisting `settings.json` fails.
    pub fn open_image(
        &mut self,
        image_id: &str,
        module: Option<SessionModule>,
    ) -> Result<(), SessionFlagError> {
        validate_image_id(image_id)?;
        self.flag.open_images.retain(|id| id != image_id);
        if self.flag.open_images.len() >= MAX_OPEN_IMAGES {
            self.flag.open_images.remove(0);
        }
        self.flag.open_images.push(image_id.to_owned());
        self.flag.clean_exit = false;
        if let Some(m) = module {
            self.flag.module = Some(m);
        }
        self.persist()
    }

    /// Removes a closed image (`dev_close_image`) and persists the updated list.
    ///
    /// # Errors
    /// Returns an I/O or JSON error if persisting `settings.json` fails.
    pub fn close_image(&mut self, image_id: &str) -> Result<(), SessionFlagError> {
        let before = self.flag.open_images.len();
        self.flag.open_images.retain(|id| id != image_id);
        if self.flag.open_images.len() != before {
            self.persist()?;
        }
        Ok(())
    }

    /// Updates the last active module and persists it.
    ///
    /// # Errors
    /// Returns an I/O or JSON error if persisting `settings.json` fails.
    pub fn set_module(&mut self, module: SessionModule) -> Result<(), SessionFlagError> {
        if self.flag.module != Some(module) {
            self.flag.module = Some(module);
            self.persist()?;
        }
        Ok(())
    }

    /// Marks a clean application shutdown: clears open images and sets `clean_exit = true`.
    ///
    /// # Errors
    /// Returns an I/O or JSON error if persisting `settings.json` fails.
    pub fn mark_clean_exit(&mut self) -> Result<(), SessionFlagError> {
        self.flag.clean_exit = true;
        self.flag.open_images.clear();
        self.persist()
    }

    /// Dismisses a pending restore prompt ("Bỏ qua") so it will not reappear on next startup.
    ///
    /// # Errors
    /// Returns an I/O or JSON error if persisting `settings.json` fails.
    pub fn dismiss(&mut self) -> Result<(), SessionFlagError> {
        self.mark_clean_exit()
    }

    fn persist(&self) -> Result<(), SessionFlagError> {
        let mut doc = read_root_object(&self.settings_path)?;
        let ui = doc.entry("ui").or_insert_with(|| Value::Object(Map::new()));
        if !ui.is_object() {
            *ui = Value::Object(Map::new());
        }
        if let Some(ui_obj) = ui.as_object_mut() {
            ui_obj.insert("session".into(), serde_json::to_value(&self.flag)?);
        }
        let bytes = serde_json::to_vec_pretty(&Value::Object(doc))?;
        write_atomic(&self.settings_path, &bytes)?;
        Ok(())
    }
}

fn validate_image_id(image_id: &str) -> Result<(), SessionFlagError> {
    if image_id.is_empty()
        || image_id.contains('/')
        || image_id.contains('\\')
        || image_id.contains(':')
        || image_id.contains("..")
        || image_id.chars().any(char::is_control)
    {
        return Err(SessionFlagError::InvalidImageId);
    }
    Ok(())
}

fn read_root_object(path: &Path) -> Result<Map<String, Value>, SessionFlagError> {
    match fs::read(path) {
        Ok(bytes) => {
            let val: Value = serde_json::from_slice(&bytes)?;
            Ok(val.as_object().cloned().unwrap_or_default())
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Map::new()),
        Err(err) => Err(err.into()),
    }
}

fn read_flag(path: &Path) -> Result<SessionFlag, SessionFlagError> {
    let root = read_root_object(path)?;
    let Some(session_val) = root
        .get("ui")
        .and_then(Value::as_object)
        .and_then(|ui| ui.get("session"))
    else {
        return Ok(SessionFlag::default());
    };
    let mut flag: SessionFlag = serde_json::from_value(session_val.clone())?;
    if flag.open_images.len() > MAX_OPEN_IMAGES {
        let drain_end = flag.open_images.len() - MAX_OPEN_IMAGES;
        flag.open_images.drain(..drain_end);
    }
    Ok(flag)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_flag_does_not_need_restore() {
        assert!(!SessionFlag::default().needs_restore());
    }

    #[test]
    fn json_shape_matches_ui_state_schema() {
        let flag = SessionFlag {
            clean_exit: false,
            open_images: vec!["img1".into()],
            module: Some(SessionModule::Edit),
        };
        let v = serde_json::to_value(&flag).expect("serialize");
        assert_eq!(
            v,
            json!({
                "clean_exit": false,
                "open_images": ["img1"],
                "module": "edit"
            })
        );
    }
}
