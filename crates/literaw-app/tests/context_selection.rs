//! SPEC-L04 context selection and preset ordering.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{fmt::Write as _, fs, io::Write as _, sync::Arc};

use literaw_app::context::{commands, order};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{
    LibChanged, LibFilter, LibScanProgress, LibSort, Library, LibrarySink, SortBy,
};
use literaw_app::preset::library_commands;
use literaw_app::session::{
    close::close_session,
    open::{OpenRequest, open_session},
};
use literaw_core::{
    graph::Roi,
    params::{SourceKind, params_hash_all},
    raw::fast_hash_file,
    settings::SettingsStore,
};
use literaw_io::{
    context::ContextCatalog,
    sidecar::{FileSoftLock, SidecarWriter, SoftLock, SourceInfo, sidecar_path},
};
use literaw_preset::{LibraryDirs, PresetLibrary, PresetListFilter};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

struct Sink;
impl LibrarySink for Sink {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
}

fn invoke(window: &WebviewWindow<MockRuntime>, command: &str, args: Value) -> Result<Value, Value> {
    let url = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: command.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: url.parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: tauri::http::HeaderMap::default(),
            invoke_key: INVOKE_KEY.into(),
        },
    )
    .map(|response| response.deserialize().unwrap())
}

// TC-INT-CTX-001
#[test]
#[allow(clippy::too_many_lines)] // Exercise the complete IPC and autosave lifecycle.
fn selection_keeps_edits_and_resolves_on_reopen() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("photos");
    fs::create_dir(&dir).unwrap();
    for filename in ["a.jpg", "b.jpg", "c.jpg"] {
        fs::write(dir.join(filename), filename).unwrap();
    }
    let library = Library::open(temp.path().join("index.db"), Arc::new(Sink)).unwrap();
    let folder = library.remember(&dir).unwrap().folder_id;
    library.refresh(&folder).unwrap();
    let ids = library
        .list_images(
            &folder,
            &LibFilter::default(),
            LibSort {
                by: SortBy::Name,
                desc: false,
            },
            0,
            10,
        )
        .unwrap()
        .items;
    let [a, b, c] = ids.as_slice() else {
        panic!("expected three indexed images")
    };
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let settings = Arc::new(SettingsStore::load(temp.path().join("settings.json")));
    let app = mock_builder()
        .manage(library)
        .manage(sessions.clone())
        .manage(writer.clone())
        .manage(settings.clone())
        .invoke_handler(tauri::generate_handler![
            commands::ctx_get,
            commands::ctx_set_for_images
        ])
        .build(mock_context(tauri::test::noop_assets()))
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .unwrap();
    let get = |id: &str| invoke(&window, "ctx_get", json!({"imageId": id})).unwrap();
    let set = |ids: &[&str], context: Value| {
        invoke(
            &window,
            "ctx_set_for_images",
            json!({"imageIds": ids, "contextId": context}),
        )
    };
    let image = dir.join("a.jpg");
    let sidecar = sidecar_path(&image);
    let open = || {
        open_session(
            &sessions,
            &writer,
            OpenRequest {
                session_id: "s".into(),
                image_id: a.image_id.clone(),
                image: &image,
                source: SourceInfo {
                    filename: "a.jpg".into(),
                    size: 5,
                    fast_hash: fast_hash_file(&image).unwrap().0,
                    kind: SourceKind::Rgb,
                    camera: None,
                    orientation: None,
                    extra: serde_json::Map::new(),
                },
                view: (
                    Roi {
                        x: 0,
                        y: 0,
                        w: 64,
                        h: 64,
                    },
                    1,
                ),
                stamp: "20270101T000000",
            },
            |_| {},
            |_| {},
            |_| {},
        )
        .unwrap();
        sessions.get("s").unwrap()
    };

    assert_eq!(get(&a.image_id), Value::Null);
    settings
        .apply_patch(&json!({"context": {"suggested_profiles": ["removed", "studio"]}}))
        .unwrap();
    assert_eq!(get(&a.image_id), "prewedding");
    let session = open();
    assert_eq!(get(&a.image_id), "prewedding");
    assert!(!sidecar.exists());
    assert_eq!(
        set(&[&a.image_id], json!("removed")).unwrap_err()["code"],
        "E_INVALID_ARG"
    );
    assert!(!sidecar.exists());

    session
        .set_params(&json!({"tone": {"shadows": 27}}), None, None)
        .unwrap();
    let before = session.params().params.0;
    let hash = |p| {
        params_hash_all(
            &literaw_core::params::DevelopParams::from_sparse_json(p, SourceKind::Rgb).unwrap(),
        )
    };
    fs::remove_file(dir.join("b.jpg")).unwrap();
    let results = set(&[&a.image_id, &b.image_id, &c.image_id], json!("male")).unwrap();
    assert_eq!(results.as_array().unwrap().len(), 3);
    assert_eq!(results[0], json!({"imageId": a.image_id, "error": null}));
    assert_eq!(results[1]["imageId"], b.image_id);
    assert_eq!(results[2], json!({"imageId": c.image_id, "error": null}));
    assert_eq!(results[1]["error"]["code"], "E_NOT_FOUND");
    assert!(!sidecar_path(&dir.join("b.jpg")).exists());
    let lock = FileSoftLock::new()
        .acquire(&sidecar_path(&dir.join("c.jpg")))
        .unwrap();
    assert_eq!(
        set(&[&c.image_id], Value::Null).unwrap()[0]["error"]["code"],
        "E_SIDECAR_LOCKED"
    );
    assert_eq!(get(&c.image_id), "mens");
    drop(lock);
    assert_eq!(session.params().params.0, before);
    assert_eq!(session.version(), 1);
    let saved: Value = serde_json::from_slice(&fs::read(&sidecar).unwrap()).unwrap();
    assert_eq!(saved["meta"]["context_id"], "mens");
    assert_eq!(hash(&saved["params"]), hash(&before));
    assert_eq!(saved["history"]["entries"].as_array().unwrap().len(), 1);
    close_session(&sessions, &writer, "s").unwrap();
    assert_eq!(open().params().params.0, before);
    assert_eq!(get(&a.image_id), "mens");

    close_session(&sessions, &writer, "s").unwrap();
    let mut removed = saved;
    removed["meta"]["context_id"] = json!("removed");
    let original = serde_json::to_vec(&removed).unwrap();
    fs::write(&sidecar, &original).unwrap();
    assert_eq!(get(&a.image_id), Value::Null);
    assert_eq!(fs::read(&sidecar).unwrap(), original);
    assert!(set(&[&a.image_id], Value::Null).unwrap()[0]["error"].is_null());
    assert_eq!(get(&a.image_id), Value::Null);
}

// TC-INT-CTX-005
#[test]
fn ranks_matching_metadata_stably_without_a_pack() {
    let temp = tempfile::tempdir().unwrap();
    let dirs = LibraryDirs {
        system_dir: temp.path().join("system"),
        user_dir: temp.path().join("user"),
        packs_dir: temp.path().join("packs"),
    };
    fs::create_dir(&dirs.system_dir).unwrap();
    for (id, context, avoid) in [
        ("neutral", "street", "food"),
        ("avoid", "mens", "male"),
        ("fit", "male", "food"),
        ("fit_two", "mens", "food"),
    ] {
        fs::write(
            dirs.system_dir.join(format!("{id}.literaw-preset.json")),
            serde_json::to_vec(&json!({
                "schema_version": 1, "id": id, "version": "1.0.0", "name": {"vi": id},
                "context": [context], "avoid_context": [avoid], "amount_default": 80,
                "groups": ["tone"], "params_schema_version": 2, "params": {"tone": {"contrast": 10}}
            }))
            .unwrap(),
        )
        .unwrap();
    }
    let library = Arc::new(PresetLibrary::open(dirs));
    library
        .reorder(&[
            "neutral".into(),
            "fit_two".into(),
            "avoid".into(),
            "fit".into(),
        ])
        .unwrap();
    let catalog = ContextCatalog::load_bundled().unwrap().catalog;
    let profile = catalog.get("mens").unwrap();
    assert!(order::recommended(&library, profile).is_empty());
    let app = mock_builder()
        .manage(library)
        .invoke_handler(tauri::generate_handler![
            commands::ctx_list,
            library_commands::preset_list
        ])
        .build(mock_context(tauri::test::noop_assets()))
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .unwrap();
    let profiles = invoke(&window, "ctx_list", json!({})).unwrap();
    assert_eq!(profiles[0]["id"], "wedding");
    assert!(
        profiles
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["recommendedPresetIds"] == json!([]))
    );

    let preset_ids = |args| {
        invoke(&window, "preset_list", args)
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|preset| preset["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        preset_ids(json!({})),
        ["neutral", "fit_two", "avoid", "fit"]
    );
    assert_eq!(
        preset_ids(json!({"rankContextId": "male"})),
        ["fit_two", "fit", "neutral", "avoid"]
    );
    assert_eq!(
        preset_ids(json!({"rankContextId": "male", "text": "avoid"})),
        ["avoid"]
    );
}

// TC-INT-CTX-005
#[test]
fn recommendations_use_installed_ids_and_filter_ineligible_pack_members() {
    // Static signature from a test publisher. The manifest is rebuilt from the fixture so
    // installation checks the same member bytes and path mapping as a released pack.
    const KEY: [u8; 32] = [
        89, 194, 76, 171, 127, 5, 200, 120, 108, 92, 192, 104, 77, 37, 154, 175, 113, 228, 141, 47,
        128, 152, 57, 74, 222, 158, 237, 96, 238, 178, 162, 132,
    ];
    const SIGNATURE: [u8; 64] = [
        244, 221, 127, 47, 143, 185, 203, 2, 58, 10, 226, 24, 100, 4, 176, 135, 99, 175, 71, 65,
        117, 118, 199, 182, 224, 204, 73, 193, 5, 238, 122, 4, 80, 130, 80, 108, 58, 181, 150, 237,
        26, 39, 125, 73, 211, 222, 80, 111, 71, 31, 109, 39, 225, 128, 193, 57, 16, 131, 24, 163,
        165, 173, 228, 7,
    ];
    use literaw_io::context::BUNDLED_PROFILES_JSON;
    use sha2::{Digest as _, Sha256};
    use zip::{ZipWriter, write::SimpleFileOptions};

    let temp = tempfile::tempdir().unwrap();
    let dirs = LibraryDirs {
        system_dir: temp.path().join("system"),
        user_dir: temp.path().join("user"),
        packs_dir: temp.path().join("packs"),
    };
    fs::create_dir(&dirs.system_dir).unwrap();
    let preset = |id: &str, skin| {
        serde_json::to_vec(&json!({
            "schema_version": 1, "id": id, "version": "1.0.0", "name": {"vi": id},
            "context": ["mens"], "skin_protect": skin, "amount_default": 80, "groups": ["tone"],
            "params_schema_version": 2, "params": {"tone": {"contrast": 10}},
            "provenance": {"source": "internal", "bap_report": "test"}
        }))
        .unwrap()
    };
    fs::write(
        dirs.system_dir.join("fit.literaw-preset.json"),
        preset("fit", 75),
    )
    .unwrap();

    let pack = temp.path().join("test.literaw-pack");
    let mut zip = ZipWriter::new(fs::File::create(&pack).unwrap());
    let mut files = Vec::new();
    for (id, skin) in [("fit", 75), ("weak", 40), ("fit_two", 65)] {
        let bytes = preset(id, skin);
        let path = format!("presets/{id}.literaw-preset.json");
        zip.start_file(&path, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
        let mut hash = String::new();
        for byte in Sha256::digest(&bytes) {
            write!(hash, "{byte:02x}").unwrap();
        }
        files.push(json!({"path": path, "sha256": hash, "bytes": bytes.len()}));
    }
    let manifest = json!({
        "pack_schema_version": 1, "id": "trend_2026_1", "version": "1.0.0",
        "name": {"vi": "Test"}, "files": files
    });
    zip.start_file("pack.json", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&serde_json::to_vec(&manifest).unwrap())
        .unwrap();
    zip.start_file("pack.sig", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&SIGNATURE).unwrap();
    drop(zip.finish().unwrap());

    let mut data: Value = serde_json::from_str(BUNDLED_PROFILES_JSON).unwrap();
    let profile = data["profiles"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["id"] == "mens")
        .unwrap();
    profile["presets"]["recommended"] = json!(["fit_two", "missing", "weak", "fit"]);
    let catalog = ContextCatalog::load_str(&data.to_string()).unwrap().catalog;
    let profile = catalog.get("mens").unwrap();
    let library = PresetLibrary::open_with_keys(dirs, &[KEY]);
    assert!(order::recommended(&library, profile).is_empty());
    assert!(matches!(
        library
            .import_pack(&pack, false, &temp.path().join("luts"))
            .unwrap(),
        literaw_preset::PackImport::Installed {
            trust: literaw_preset::PackTrust::Verified,
            ..
        }
    ));

    let recommended = order::recommended(&library, profile);
    assert_eq!(recommended.len(), 2);
    assert_eq!(recommended[0], "fit_two");
    assert_ne!(recommended[1], "fit");
    assert_ne!(recommended[1], "weak");
    let mut presets = library.list(&PresetListFilter::default());
    order::rank_presets(&mut presets, profile, &recommended);
    assert_eq!(presets[0].id, "fit_two");
    assert_eq!(presets[1].id, recommended[1]);
    assert_eq!(presets[2].id, "fit");
    library.uninstall_pack("trend_2026_1").unwrap();
    assert!(order::recommended(&library, profile).is_empty());
}
