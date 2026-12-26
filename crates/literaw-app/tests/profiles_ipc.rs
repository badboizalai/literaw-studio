//! TC-INT-COLOR-002: `dev_list_profiles` / `profile_import_dcp` (SPEC-P04 REQ-P04-09..11).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::sync::{Arc, mpsc};

use dcp_gen::{dcp_syn_malformed, dcp_syn_valid};
use literaw_app::ipc::error::{ErrorCode, ParamValue};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::preset::save::{PresetExportFormat, preset_export, preset_save};
use literaw_app::profiles::commands::{ProfilesDir, dev_list_profiles, profile_import_dcp};
use literaw_app::session::edit_session::EditSession;
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, ParamStore, SourceKind};
use literaw_preset::{Category, LibraryDirs, PresetGroup, PresetLibrary, PresetNameText};
use tauri::Manager;

fn app(root: &Path, params: DevelopParams) -> tauri::App<tauri::test::MockRuntime> {
    let sessions = SessionRegistry::default();
    let view = Roi {
        x: 0,
        y: 0,
        w: 16,
        h: 16,
    };
    sessions.open(
        EditSession::new(
            "s",
            "img",
            ParamStore::new(params, SourceKind::Raw),
            (view, 1),
            mpsc::channel().0,
            |_| {},
        )
        .bind_sidecar(root.join("src.raf"), None),
    );
    tauri::test::mock_builder()
        .manage(sessions)
        .manage(ProfilesDir(root.join("profiles")))
        .manage(Arc::new(PresetLibrary::open(LibraryDirs {
            system_dir: root.join("system"),
            user_dir: root.join("user"),
            packs_dir: root.join("packs"),
        })))
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap()
}

fn write(root: &Path, name: &str, bytes: &[u8]) -> String {
    let path = root.join(name);
    fs::write(&path, bytes).unwrap();
    path.to_str().unwrap().to_owned()
}

// TC-INT-COLOR-002
#[tokio::test]
async fn valid_dcp_is_copied_into_the_profile_dir_and_listed() {
    let root = tempfile::tempdir().unwrap();
    let app = app(root.path(), DevelopParams::default());
    let (_, bytes) = dcp_syn_valid().remove(0);
    let source = write(root.path(), "user.dcp", &bytes);

    let id = profile_import_dcp(app.state(), source.clone())
        .await
        .unwrap();
    let hash = blake3::hash(&bytes).to_hex().to_string();
    assert_eq!(id.0, format!("dcp:{hash}"));
    let dcp_dir = root.path().join("profiles/dcp");
    assert_eq!(
        fs::read(dcp_dir.join(format!("{hash}.dcp"))).unwrap(),
        bytes
    );
    // Importing the same file again is not an error and leaves one copy.
    assert_eq!(profile_import_dcp(app.state(), source).await.unwrap(), id);
    assert_eq!(fs::read_dir(&dcp_dir).unwrap().count(), 1);

    let list = dev_list_profiles(app.state(), app.state(), "s".into())
        .await
        .unwrap();
    let ids: Vec<&str> = list.iter().map(|p| p.id.0.as_str()).collect();
    assert_eq!(ids, ["camera_matrix", "vn_neutral", id.0.as_str()]);
    assert_eq!(list[2].source, "dcp");
    assert_eq!(list[2].display_name.as_deref(), Some("SYN Single"));
    assert_eq!(list[2].name_key, None);
    assert_eq!(
        list[1].name_key.as_deref(),
        Some("edit.profile.name.vn_neutral")
    );

    let missing = dev_list_profiles(app.state(), app.state(), "nope".into()).await;
    assert_eq!(missing.unwrap_err().code, ErrorCode::NotFound);
}

// TC-INT-COLOR-002
#[tokio::test]
async fn broken_dcp_is_invalid_arg_and_nothing_is_copied() {
    let root = tempfile::tempdir().unwrap();
    let app = app(root.path(), DevelopParams::default());
    let mut cases = dcp_syn_malformed();
    cases.push(("oversized", vec![0; 8 * 1024 * 1024 + 1]));
    cases.push(("empty", Vec::new()));

    for (name, bytes) in cases {
        let source = write(root.path(), "bad.dcp", &bytes);
        let err = profile_import_dcp(app.state(), source).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidArg, "{name}");
        assert_eq!(err.message_key, "common.error.profile_invalid", "{name}");
        let params = err.params.unwrap();
        assert_eq!(params["path"], ParamValue::Str("dcp".into()), "{name}");
        assert!(params.contains_key("reason"), "{name}");
    }
    // A relative path or a directory is refused before anything is read.
    for bad in ["user.dcp".to_owned(), root.path().display().to_string()] {
        let err = profile_import_dcp(app.state(), bad).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidArg);
    }
    let gone = root.path().join("gone.dcp").display().to_string();
    let err = profile_import_dcp(app.state(), gone).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
    assert!(!root.path().join("profiles/dcp").exists());
}

// TC-INT-COLOR-002: embed policy 2 ("never") is not copied into an exported preset.
#[tokio::test]
async fn never_embed_dcp_is_not_copied_into_a_preset_export() {
    let root = tempfile::tempdir().unwrap();
    let (_, bytes) = dcp_syn_valid()
        .into_iter()
        .find(|(_, b)| {
            literaw_color::dcp::parse_dcp(b, &literaw_color::dcp::DcpLimits::default())
                .is_ok_and(|d| d.embed_policy == 2)
        })
        .unwrap();
    let id = format!("dcp:{}", blake3::hash(&bytes).to_hex());
    let mut params = DevelopParams::default();
    params.profile.id.clone_from(&id);
    let app = app(root.path(), params);
    let source = write(root.path(), "never.dcp", &bytes);
    assert_eq!(profile_import_dcp(app.state(), source).await.unwrap().0, id);

    let preset = preset_save(
        app.state(),
        app.state(),
        "s".into(),
        PresetNameText {
            vi: "Tone".into(),
            en: None,
        },
        vec![PresetGroup::Color],
        Category::Portrait,
        Vec::new(),
        None,
    )
    .await
    .unwrap()
    .preset_id;
    let out = root.path().join("out.literaw-preset.json");
    preset_export(
        app.state(),
        vec![preset],
        PresetExportFormat::Json,
        out.display().to_string(),
        true,
    )
    .await
    .unwrap();
    let exported = fs::read(out).unwrap();
    let text = String::from_utf8(exported).unwrap();
    assert!(text.contains(&id), "the preset refers to the profile by id");
    // Only the reference travels: far smaller than the profile, and none of its content.
    assert!(!text.contains("SYN ") && !text.contains("LiteRAW Virtual Cam"));
    assert!(text.len() < 4096, "{}", text.len());
}
