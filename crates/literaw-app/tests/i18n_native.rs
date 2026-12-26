#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use literaw_app::i18n::{Catalog, folder_dialog_title, install};
use literaw_app::ipc::events::SettingsChanged;
use literaw_core::settings::SettingsStore;
use serde_json::json;
use tauri::Emitter;
use tauri::test::{mock_builder, mock_context, noop_assets};

// TC-INT-I18N-001
#[test]
fn folder_title_follows_locale_settings_events() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = Arc::new(SettingsStore::load(&path));
    let app = mock_builder()
        .manage(Arc::clone(&store))
        .build(mock_context(noop_assets()))
        .unwrap();

    install(&app);

    let vi = folder_dialog_title(app.handle());
    assert_eq!(vi, "M\u{1edf} th\u{1b0} m\u{1ee5}c...");

    let (_, paths) = store.apply_patch(&json!({"locale": "en"})).unwrap();
    app.emit(
        "settings://changed",
        SettingsChanged {
            paths: vec!["/theme".into()],
        },
    )
    .unwrap();
    assert_eq!(folder_dialog_title(app.handle()), vi);

    app.emit("settings://changed", SettingsChanged { paths })
        .unwrap();
    assert_eq!(folder_dialog_title(app.handle()), "Open folder...");

    let restarted = mock_builder()
        .manage(Arc::new(SettingsStore::load(&path)))
        .build(mock_context(noop_assets()))
        .unwrap();
    install(&restarted);
    assert_eq!(folder_dialog_title(restarted.handle()), "Open folder...");

    store.apply_patch(&json!({"locale": "vi"})).unwrap();
    app.emit(
        "settings://changed",
        SettingsChanged {
            paths: vec!["/".into()],
        },
    )
    .unwrap();
    assert_eq!(folder_dialog_title(app.handle()), vi);
}

// TC-INT-I18N-001
#[test]
fn catalog_keeps_locale_and_interpolates_native_messages() {
    let mut catalog = Catalog::embedded();
    catalog.set_locale("en");
    catalog.set_locale("unsupported");
    assert_eq!(
        catalog.tr("common.menu.file.open_folder", &[]),
        "Open folder..."
    );
    assert_eq!(
        catalog.tr(
            "common.face.status.item",
            &[("index", "{total}"), ("total", "3")],
        ),
        "Face {total} of 3"
    );
    assert_eq!(catalog.tr("missing.key", &[]), "missing.key");
}
