//! Embedded translations for native UI (SPEC-F05 REQ-F05-22).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use literaw_core::settings::{Locale, SettingsStore};
use serde_json::Value;
use tauri::{App, AppHandle, Listener, Manager, Runtime};
use tauri_specta::Event;

use crate::ipc::events::SettingsChanged;

const FOLDER_TITLE_KEY: &str = "common.menu.file.open_folder";

/// Native strings from the same locale files used by the webview.
pub struct Catalog {
    locale: &'static str,
    maps: HashMap<&'static str, HashMap<String, String>>,
}

impl Catalog {
    /// Loads the embedded catalogs and selects Vietnamese by default.
    #[must_use]
    pub fn embedded() -> Self {
        let mut maps = HashMap::new();
        for (id, source) in [
            ("vi", include_str!("../../../locales/vi.json")),
            ("en", include_str!("../../../locales/en.json")),
        ] {
            let mut messages = HashMap::new();
            match serde_json::from_str(source) {
                Ok(tree) => flatten(tree, String::new(), &mut messages),
                Err(error) => {
                    tracing::error!(locale = id, %error, "invalid embedded native catalog");
                }
            }
            maps.insert(id, messages);
        }
        Self { locale: "vi", maps }
    }

    /// Selects an embedded locale. Unknown IDs leave the selection unchanged.
    pub fn set_locale(&mut self, id: &str) {
        if let Some((&id, _)) = self.maps.get_key_value(id) {
            self.locale = id;
        } else {
            tracing::warn!(locale = id, "unsupported native locale");
        }
    }

    /// Resolves the key in the current locale, then English, then returns the key.
    /// Native templates support simple named placeholders.
    #[must_use]
    pub fn tr(&self, key: &str, params: &[(&str, &str)]) -> String {
        let lookup = |id| self.maps.get(id).and_then(|map| map.get(key));
        let Some(template) = lookup(self.locale).or_else(|| lookup("en")) else {
            return key.to_owned();
        };
        if params.is_empty() {
            return template.clone();
        }

        let mut result = String::with_capacity(template.len());
        for part in template.split_inclusive('}') {
            if let Some((prefix, name)) = part.strip_suffix('}').and_then(|s| s.rsplit_once('{'))
                && let Some((_, value)) = params.iter().find(|(param, _)| *param == name)
            {
                result.push_str(prefix);
                result.push_str(value);
            } else {
                result.push_str(part);
            }
        }
        result
    }
}

fn flatten(node: Value, key: String, messages: &mut HashMap<String, String>) {
    match node {
        Value::Object(children) => {
            for (name, child) in children {
                let child_key = if key.is_empty() {
                    name
                } else {
                    format!("{key}.{name}")
                };
                flatten(child, child_key, messages);
            }
        }
        Value::String(message) => {
            messages.insert(key, message);
        }
        _ => {}
    }
}

fn select_from_settings(catalog: &mut Catalog, store: &SettingsStore) {
    catalog.set_locale(match store.get().locale {
        Locale::Vi => "vi",
        Locale::En => "en",
    });
}

/// Installs the native catalog and listens for changes to the persisted locale.
/// Call once during app setup, after registering the settings store.
pub fn install<R: Runtime>(app: &App<R>) {
    let store = Arc::clone(app.state::<Arc<SettingsStore>>().inner());
    let mut catalog = Catalog::embedded();
    select_from_settings(&mut catalog, &store);
    let catalog = Arc::new(Mutex::new(catalog));
    app.manage(Arc::clone(&catalog));

    app.listen(SettingsChanged::NAME, move |event| {
        if let Ok(change) = serde_json::from_str::<SettingsChanged>(event.payload())
            && change
                .paths
                .iter()
                .any(|p| matches!(p.as_str(), "/" | "/locale"))
        {
            let mut catalog = catalog.lock().unwrap_or_else(PoisonError::into_inner);
            select_from_settings(&mut catalog, &store);
        }
    });
}

/// Returns the title to use when opening the native folder picker.
#[must_use]
pub fn folder_dialog_title<R: Runtime>(app: &AppHandle<R>) -> String {
    app.state::<Arc<Mutex<Catalog>>>()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .tr(FOLDER_TITLE_KEY, &[])
}
