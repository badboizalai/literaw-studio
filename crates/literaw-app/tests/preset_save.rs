//! SPEC-L01 save and standalone export through the IPC commands.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use literaw_app::ipc::{error::ErrorCode, version::SessionRegistry};
use literaw_app::preset::save::{PresetExportFormat, preset_export, preset_save};
use literaw_app::session::edit_session::EditSession;
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, PARAMS_SCHEMA_VERSION, ParamStore, SourceKind};
use literaw_preset::{
    Category, LibraryDirs, PresetGroup, PresetLibrary, PresetListFilter, PresetNameText,
    load_preset, rule_of,
};
use serde_json::{Value, json};
use tauri::Manager;

fn dirs(root: &Path) -> LibraryDirs {
    LibraryDirs {
        system_dir: root.join("system"),
        user_dir: root.join("user"),
        packs_dir: root.join("packs"),
    }
}

fn app(
    root: &Path,
    params: DevelopParams,
    kind: SourceKind,
) -> tauri::App<tauri::test::MockRuntime> {
    let sessions = SessionRegistry::default();
    sessions.open(
        EditSession::new(
            "s",
            "private-image-id",
            ParamStore::new(params, kind),
            (
                Roi {
                    x: 0,
                    y: 0,
                    w: 16,
                    h: 16,
                },
                1,
            ),
            mpsc::channel().0,
            |_| {},
        )
        .bind_sidecar(root.join("private-source.raf"), None),
    );
    tauri::test::mock_builder()
        .manage(sessions)
        .manage(Arc::new(PresetLibrary::open(dirs(root))))
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap()
}

async fn save(
    app: &tauri::App<tauri::test::MockRuntime>,
    groups: Vec<PresetGroup>,
    folder: Option<&str>,
) -> Result<String, ErrorCode> {
    preset_save(
        app.state(),
        app.state(),
        "s".into(),
        PresetNameText {
            vi: "Tone kem".into(),
            en: None,
        },
        groups,
        Category::Portrait,
        vec!["cream".into()],
        folder.map(str::to_owned),
    )
    .await
    .map(|response| response.preset_id)
    .map_err(|error| error.code)
}

fn assert_selected(params: &Value, overlay: &Value, path: &str, groups: &[PresetGroup]) {
    if let Some(object) = params.as_object() {
        for (key, value) in object {
            assert_selected(value, overlay, &format!("{path}/{key}"), groups);
        }
    } else if matches!(
        path,
        "/look/skin_protect" | "/look/skin_protect_scope" | "/presence/skin_protect"
    ) {
        assert!(overlay.pointer(path).is_none(), "{path}");
    } else if rule_of(path)
        .and_then(|(_, group)| group)
        .is_some_and(|g| groups.contains(&g))
    {
        assert_eq!(overlay.pointer(path), Some(params), "{path}");
    } else {
        assert!(overlay.pointer(path).is_none(), "{path}");
    }
}

// TC-INT-PRESET-003
#[tokio::test]
async fn saves_all_selected_leaves_and_lists_the_preset_immediately() {
    let root = tempfile::tempdir().unwrap();
    let mut params = DevelopParams::default();
    params.tone.shadows = 18;
    params.hsl.orange.s = -10;
    params.geometry.crop.x = 0.2;
    params.look.skin_protect = 65;
    params.masks.push(json!({"image": "private-mask"}));
    params.retouch.layers.push(json!({"face": "private-face"}));
    let full = serde_json::to_value(&params).unwrap();
    let app = app(root.path(), params, SourceKind::Raw);
    let groups = vec![PresetGroup::Tone, PresetGroup::Color];

    assert_eq!(
        save(&app, groups.clone(), Some("../outside")).await,
        Err(ErrorCode::InvalidArg)
    );
    #[cfg(unix)]
    {
        let user = dirs(root.path()).user_dir;
        let outside = root.path().join("outside");
        fs::create_dir(&user).unwrap();
        fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, user.join("alias")).unwrap();
        assert_eq!(
            save(&app, groups.clone(), Some("alias/subfolder")).await,
            Err(ErrorCode::InvalidArg)
        );
        assert!(fs::read_dir(&outside).unwrap().next().is_none());
    }
    let start = Instant::now();
    let id = save(&app, groups.clone(), Some("portraits/cream"))
        .await
        .unwrap();
    let library = app.state::<Arc<PresetLibrary>>();
    let entries = library.list(&PresetListFilter::default());
    assert!(start.elapsed() <= Duration::from_secs(1));
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, id);
    assert_eq!(entries[0].folder.as_deref(), Some("portraits/cream"));
    let path = dirs(root.path())
        .user_dir
        .join("portraits/cream")
        .join(format!("{id}.literaw-preset.json"));
    let bytes = fs::read_to_string(path).unwrap();
    let loaded = load_preset(bytes.as_bytes()).unwrap();
    let file = loaded.file;
    assert!(loaded.report.ignored_paths.is_empty());
    assert_selected(&full, &file.params, "", &groups);
    assert_eq!(file.skin_protect, Some(65));
    assert_eq!(file.params_schema_version, PARAMS_SCHEMA_VERSION);
    for private in ["private-", "fast_hash", "exif", "masks", "retouch"] {
        assert!(!bytes.contains(private), "{private}");
    }
    assert_eq!(
        serde_json::to_value(&file.provenance).unwrap()["source"],
        "user"
    );
    assert_eq!(library.get(&id).unwrap().file, file);
}

// TC-UNIT-PRESET-002
#[tokio::test]
async fn tone_kem_canonical_snapshot_and_numeric_values() {
    let root = tempfile::tempdir().unwrap();
    let mut params = DevelopParams::default();
    params.exposure.ev = 0.126;
    params.tone.shadows = 12;
    let app = app(root.path(), params, SourceKind::Raw);
    let id = save(&app, vec![PresetGroup::Tone], None).await.unwrap();
    let bytes = fs::read_to_string(
        dirs(root.path())
            .user_dir
            .join(format!("{id}.literaw-preset.json")),
    )
    .unwrap();
    let expected_params: Value = serde_json::from_str(concat!(
        r#"{"curve":{"b":[],"g":[],"lift_blacks":0,"parametric":{"darks":0,"highlights":0,"lights":0,"shadows":0,"splits":[0.25,0.5,0.75]},"r":[],"rgb":[]},"#,
        r#""exposure":{"ev":0.13},"presence":{"clarity":0,"dehaze":0,"texture":0},"#,
        r#""tone":{"blacks":0,"contrast":0,"highlights":0,"shadows":12,"whites":0}}"#
    ))
    .unwrap();
    let mut expected = json!({
        "$schema": "https://literaw.app/schema/preset/1.json",
        "amount_default": 100,
        "category": "portrait",
        "groups": ["tone"],
        "id": id,
        "name": {"vi": "Tone kem"},
        "params": expected_params,
        "params_schema_version": PARAMS_SCHEMA_VERSION,
        "provenance": {"source": "user"},
        "schema_version": 1,
        "tags": ["cream"],
        "version": "1.0.0"
    });
    expected.sort_all_objects();
    assert_eq!(bytes, expected.to_string());
    assert_eq!(
        save(&app, vec![PresetGroup::Tone], None)
            .await
            .unwrap()
            .len(),
        id.len()
    );
    assert_eq!(
        app.state::<Arc<PresetLibrary>>()
            .list(&PresetListFilter::default())
            .len(),
        2
    );
}

// TC-INT-PRESET-003
#[tokio::test]
async fn saves_explicit_opt_in_groups_and_source_specific_defaults() {
    let root = tempfile::tempdir().unwrap();
    let mut params = DevelopParams::defaults_for(SourceKind::Rgb);
    params.wb.temp_k = 5682;
    let app = app(root.path(), params, SourceKind::Rgb);
    let id = save(&app, vec![PresetGroup::Wb, PresetGroup::Detail], None)
        .await
        .unwrap();
    let loaded = app.state::<Arc<PresetLibrary>>().get(&id).unwrap();
    assert_eq!(loaded.file.params["wb"]["temp_k"], 5700);
    assert_eq!(loaded.file.params["denoise"]["chroma"], 0);
    assert_eq!(loaded.file.params["sharpen"]["amount"], 0);
    assert!(loaded.file.skin_protect.is_none());
}

// TC-INT-PRESET-003
#[tokio::test]
async fn json_export_validates_the_path_and_keeps_only_the_lut_reference() {
    let root = tempfile::tempdir().unwrap();
    let app = app(root.path(), DevelopParams::default(), SourceKind::Rgb);
    let library = app.state::<Arc<PresetLibrary>>();
    let source = root.path().join("source.literaw-preset.json");
    fs::write(
        &source,
        json!({
            "schema_version": 1, "id": "test_lut", "version": "1.0.0",
            "name": {"vi": "LUT"}, "amount_default": 100, "groups": ["look"],
            "params_schema_version": PARAMS_SCHEMA_VERSION,
            "params": {"look": {"lut_id": "u_0123456789abcdef"}},
            "assets": {"lut": {"file": "asset.cube", "sha256": "0".repeat(64), "license": "MIT"}}
        })
        .to_string(),
    )
    .unwrap();
    let (id, _) = library.import_file(&source).unwrap();
    let export = |ids: Vec<String>, path: &str| {
        preset_export(
            app.state(),
            ids,
            PresetExportFormat::Json,
            root.path().join(path).display().to_string(),
            true,
        )
    };
    assert_eq!(
        export(vec![], "empty.literaw-preset.json")
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidArg
    );
    assert_eq!(
        export(vec![id.clone()], "image.raf")
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidArg
    );
    let dest = root.path().join("Tone.LITERAW-PRESET.JSON");
    export(vec![id.clone()], "Tone.LITERAW-PRESET.JSON")
        .await
        .unwrap();
    let bytes = fs::read(&dest).unwrap();
    let exported = load_preset(&bytes).unwrap().file;
    assert!(exported.assets.is_empty());
    assert_eq!(exported.params["look"]["lut_id"], "u_0123456789abcdef");
    export(vec![id], "Tone.LITERAW-PRESET.JSON")
        .await
        .unwrap_err();
    assert_eq!(fs::read(dest).unwrap(), bytes);
}

// TC-INT-PRESET-003
#[test]
fn killed_writer_leaves_no_visible_or_partial_preset() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    let root = tempfile::tempdir().unwrap();
    let user = dirs(root.path()).user_dir;
    fs::create_dir(&user).unwrap();
    let mut writer = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "write_partial_preset_in_child",
            "--ignored",
            "--nocapture",
        ])
        .env("LITERAW_PRESET_CRASH_TEST_DIR", &user)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let output = BufReader::new(writer.stdout.take().unwrap());
    let wrote = output
        .lines()
        .any(|line| line.unwrap().contains("partial preset written"));
    if wrote {
        writer.kill().unwrap();
    }
    assert!(!writer.wait().unwrap().success());
    assert!(wrote, "child exited before writing the temporary file");
    assert_eq!(fs::read_dir(&user).unwrap().count(), 1);
    assert!(!user.join("interrupted.literaw-preset.json").exists());
    assert!(
        PresetLibrary::open(dirs(root.path()))
            .list(&PresetListFilter::default())
            .is_empty()
    );
}

#[test]
#[ignore = "subprocess for TC-INT-PRESET-003"]
fn write_partial_preset_in_child() {
    use literaw_io::export::encode::atomic::AtomicFile;
    use std::io::{Read, Write};

    let Some(dir) = std::env::var_os("LITERAW_PRESET_CRASH_TEST_DIR") else {
        return;
    };
    let mut writer =
        AtomicFile::create(Path::new(&dir), "interrupted.literaw-preset.json").unwrap();
    writer.write_all(br#"{"schema_version":"#).unwrap();
    println!("partial preset written");
    std::io::stdout().flush().unwrap();
    std::io::stdin().read_exact(&mut [0]).unwrap();
    writer.commit(false).unwrap();
}
