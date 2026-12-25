//! SPEC-L01: apply through the IPC handlers, including the real autosave and History path.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Instant;

use literaw_app::ipc::{error::ErrorCode, version::SessionRegistry};
use literaw_app::preset::commands::{preset_amount_state, preset_apply, preset_set_amount};
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session, set_history_persist};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::{GeomMap, crop::fit_crop};
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_io::sidecar::{SidecarWriter, SourceInfo};
use literaw_preset::{LibraryDirs, PresetGroup, PresetLibrary};
use serde_json::{Value, json};
use tauri::{Manager, test::MockRuntime};

const FILE: &str = "v24_all_groups_combined";
const FRAME: SourceFrame = SourceFrame {
    size: (3000, 2000),
    exif: 1,
    focal_35mm: None,
};

struct Fixture {
    app: tauri::App<MockRuntime>,
    writer: Arc<SidecarWriter>,
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let library = PresetLibrary::open(LibraryDirs {
            system_dir: dir.path().into(),
            user_dir: dir.path().join("user"),
            packs_dir: dir.path().join("packs"),
        });
        let app = tauri::test::mock_builder()
            .manage(SessionRegistry::default())
            .manage(Arc::new(library))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let f = Self {
            app,
            writer: Arc::new(SidecarWriter::start()),
            dir,
        };
        f.write(&json!({}));
        f.app.state::<Arc<PresetLibrary>>().refresh();
        f
    }

    fn write(&self, patch: &Value) {
        let mut file: Value = serde_json::from_str(include_str!(
            "../../literaw-preset/tests/fixtures/valid/v24_all_groups_combined.literaw-preset.json"
        ))
        .unwrap();
        file.as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        std::fs::write(
            self.dir.path().join(format!("{FILE}.literaw-preset.json")),
            file.to_string(),
        )
        .unwrap();
    }

    fn open(&self) -> Arc<EditSession> {
        let registry = self.app.state::<SessionRegistry>();
        registry.close("s");
        open_session(
            &registry,
            &self.writer,
            OpenRequest {
                session_id: "s".into(),
                image_id: "img".into(),
                image: &self.dir.path().join("image.raf"),
                source: SourceInfo {
                    filename: "image.raf".into(),
                    size: 4,
                    fast_hash: "blake3:abcd".into(),
                    kind: SourceKind::Raw,
                    camera: None,
                    orientation: None,
                    extra: serde_json::Map::new(),
                },
                view: (
                    Roi {
                        x: 0,
                        y: 0,
                        w: 300,
                        h: 200,
                    },
                    1,
                ),
                stamp: "20261225T000000",
            },
            |_| {},
            |_| {},
            |_| {},
        )
        .unwrap();
        let session = registry.get("s").unwrap();
        session.set_source_frame(FRAME);
        session
    }

    async fn apply(&self, amount: i32, groups: Option<Vec<PresetGroup>>) -> Value {
        json!(
            preset_apply(
                self.app.state(),
                self.app.state(),
                "s".into(),
                FILE.into(),
                amount,
                groups
            )
            .await
            .unwrap()
        )
    }

    async fn set(&self, amount: i32) -> Result<u32, ErrorCode> {
        preset_set_amount(self.app.state(), self.app.state(), "s".into(), amount)
            .await
            .map(|v| v.params_version)
            .map_err(|e| e.code)
    }

    async fn state(&self) -> Value {
        json!(
            preset_amount_state(self.app.state(), self.app.state(), "s".into())
                .await
                .unwrap()
        )
    }
}

// TC-INT-PRESET-001
#[tokio::test]
async fn one_patch_coalesces_and_zero_restarts_the_chain() {
    let f = Fixture::new();
    let s = f.open();
    let tone = Some(vec![PresetGroup::Tone]);
    assert_eq!(f.apply(0, tone.clone()).await["paramsVersion"], 0);
    assert_eq!(s.history_list().head, 0);
    assert_eq!(f.set(-1).await, Err(ErrorCode::InvalidArg));
    assert_eq!(f.set(201).await, Err(ErrorCode::InvalidArg));
    assert_eq!(f.apply(80, tone).await["paramsVersion"], 1);
    assert_eq!(f.set(60).await, Ok(2));
    assert_eq!(f.set(40).await, Ok(3));
    let list = s.history_list();
    assert_eq!(list.head, 1);
    let e = &list.entries[0];
    assert_eq!(e.source, "preset");
    assert_eq!(e.label_key, "common.history.preset_apply");
    let p = &e.label_params.as_ref().unwrap().0;
    assert_eq!(p["amount"], 40);
    assert_eq!(p["preset_id"], FILE);
    assert_eq!(p["preset_hash"].as_str().unwrap().len(), 64);
    assert_eq!(p["groups"], "tone");
    assert_eq!(s.params().params.0["tone"]["shadows"], 8);
    f.set(0).await.unwrap();
    assert_eq!(s.params().params.0, json!({}));
    assert_eq!(s.history_list().head, 0);
    assert_eq!(f.state().await["amount"], 0);
    f.set(50).await.unwrap();
    assert_eq!(
        s.history_list().entries[0].label_key,
        "common.history.preset_apply"
    );
    s.undo().unwrap();
    assert_eq!(f.state().await["detachedReason"], "undone");
    s.redo().unwrap();
    assert_eq!(f.state().await["amount"], 50);
}

// TC-INT-PRESET-002
#[tokio::test]
async fn reopen_uses_original_old_and_checks_edits_and_file() {
    let f = Fixture::new();
    let s = f.open();
    s.set_params(&json!({"tone":{"shadows":-20}}), None, None)
        .unwrap();
    f.apply(80, Some(vec![PresetGroup::Tone])).await;
    let s = f.open();
    f.set(30).await.unwrap();
    assert_eq!(
        s.history_list().entries[2].label_key,
        "common.history.preset_amount"
    );
    let s = f.open();
    s.set_params(&json!({"vibrance":17}), None, None).unwrap();
    assert_eq!(f.state().await["amount"], 30);
    f.set(50).await.unwrap();
    assert_eq!(s.params().params.0["tone"]["shadows"], Value::Null);
    assert_eq!(s.params().params.0["tone"]["contrast"], 5);
    assert_eq!(s.params().params.0["vibrance"], 17);
    s.set_params(&json!({"tone":{"shadows":7}}), None, None)
        .unwrap();
    assert_eq!(f.state().await["detachedReason"], "edited");
    assert_eq!(f.set(20).await, Err(ErrorCode::InvalidState));
    s.undo().unwrap();
    assert_eq!(f.state().await["active"], true);
    f.write(&json!({"version":"2.0.0"}));
    assert_eq!(f.state().await["detachedReason"], "preset_changed");
    std::fs::remove_file(f.dir.path().join(format!("{FILE}.literaw-preset.json"))).unwrap();
    assert_eq!(f.set(20).await, Err(ErrorCode::InvalidState));
}

// TC-UNIT-PRESET-023
#[tokio::test]
async fn selected_groups_fit_crop_and_report_unavailable_parts() {
    use PresetGroup::{Color, CropAspect, Retouch, Tone, Wb};
    let f = Fixture::new();
    let s = f.open();
    let applied = f.apply(100, None).await;
    let params = s.params().params.0;
    for k in ["wb", "retouch", "geometry", "lens"] {
        assert!(params.get(k).is_none());
    }
    assert_eq!(params["vibrance"], 12);
    assert!(
        applied["report"]["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["path"] == "/look/lut_id")
    );
    assert_eq!(params["look"]["amount"], Value::Null);
    s.undo().unwrap();
    f.apply(100, Some(vec![Color])).await;
    assert_eq!(
        s.params().params.0["look"],
        json!({"skin_protect":60,"skin_protect_scope":"color_stack"})
    );
    s.undo().unwrap();
    let result = f
        .apply(100, Some(vec![CropAspect, Wb, Tone, Retouch]))
        .await;
    assert_eq!(s.history_list().head, 1);
    assert_eq!(
        s.history_list().entries[0].label_params.as_ref().unwrap().0["groups"],
        "tone,wb,retouch,crop_aspect"
    );
    let p = s.params().params.0;
    assert!(p["vibrance"].is_null());
    assert_eq!(p["wb"]["mode"], "custom");
    assert_eq!(p["geometry"]["crop"]["aspect"], "4:5");
    let expected = fit_crop(
        &GeomMap::of_image(&DevelopParams::default().geometry, &FRAME, None),
        0.8,
    );
    assert!((p["geometry"]["crop"]["w"].as_f64().unwrap() - expected.w).abs() < 1e-6);
    assert_eq!(result["report"]["skipped"][0]["path"], "/retouch_recipe");
    f.set(0).await.unwrap();
    assert_eq!(s.params().params.0, json!({}));
    f.write(&json!({"params":{"geometry":{"crop":{"aspect":"free"}}}}));
    let result = f.apply(100, Some(vec![CropAspect])).await;
    assert_eq!(
        result["report"]["skipped"][0]["path"],
        "/geometry/crop/aspect"
    );
    assert_eq!(s.history_list().head, 0);
}

// TC-INT-PRESET-002 — plan §6
#[tokio::test]
async fn reconstruct_from_200_entries_then_truncate() {
    set_history_persist(200);
    let f = Fixture::new();
    let s = f.open();
    f.apply(80, Some(vec![PresetGroup::Tone])).await;
    for n in 1..=199 {
        s.set_params(&json!({"saturation":n%2}), None, Some(n.to_string()))
            .unwrap();
    }
    let s = f.open();
    assert_eq!(s.history_list().head, 200);
    let start = Instant::now();
    let state = f.state().await;
    eprintln!(
        "200 entries including load and IPC handler: {:?}",
        start.elapsed()
    );
    assert_eq!(state["active"], true);
    f.set(30).await.unwrap();
    assert_eq!(s.params().params.0["tone"]["shadows"], 6);
    let s = f.open();
    assert_eq!(s.history_list().head, 200);
    assert_eq!(f.state().await["detachedReason"], "truncated");
    assert_eq!(f.set(40).await, Err(ErrorCode::InvalidState));
}

// TC-INT-PRESET-001: a zeroed application has no History entry to recover from.
#[tokio::test]
async fn zero_plan_survives_an_unrelated_edit() {
    let f = Fixture::new();
    let s = f.open();
    f.apply(80, Some(vec![PresetGroup::Tone])).await;
    f.set(0).await.unwrap();
    s.set_params(&json!({"saturation":14}), None, None).unwrap();
    f.set(40).await.unwrap();
    assert_eq!(s.params().params.0["saturation"], 14);
    assert_eq!(
        s.history_list().entries[1].label_key,
        "common.history.preset_apply"
    );
}

// TC-UNIT-PRESET-023: newer paths, unavailable AI and unsupported aspects are non-blocking.
#[tokio::test]
async fn unsupported_parts_do_not_overwrite_other_settings() {
    let f = Fixture::new();
    let s = f.open();
    f.write(&json!({"params_schema_version":3,"params":{
        "tone":{"contrast":200,"future":1},
        "geometry":{"crop":{"aspect":"custom"}},
        "denoise":{"mode":"ai","ai_strength":90}
    }}));
    let result = f
        .apply(
            100,
            Some(vec![
                PresetGroup::Tone,
                PresetGroup::Detail,
                PresetGroup::CropAspect,
            ]),
        )
        .await;
    assert_eq!(result["report"]["clamped"][0]["path"], "/tone/contrast");
    let skipped = result["report"]["skipped"].as_array().unwrap();
    for path in ["/tone/future", "/geometry/crop/aspect", "/denoise/mode"] {
        assert!(skipped.iter().any(|item| item["path"] == path));
    }
    assert_eq!(s.params().params.0, json!({"tone":{"contrast":100}}));
}
