//! SPEC-L04 context apply through the session, History and sidecar.
#![allow(clippy::unwrap_used)]

use std::cell::Cell;
use std::fmt::Write as _;
use std::io::Write as _;
use std::{fs, sync::Arc};

use literaw_ai::face::{
    AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6, PointN, Pose, RectN,
};
use literaw_ai::runtime::{Precision, ProviderClass};
use literaw_app::{
    context::{apply::apply, order},
    ipc::{
        error::{ErrorCode, IpcError},
        version::SessionRegistry,
    },
    session::{
        close::close_session,
        edit_session::EditSession,
        open::{OpenRequest, open_session},
        skin::{SkinBackend, SkinPlane},
    },
};
use literaw_core::{
    graph::Roi,
    nodes::wb::{TINT_TO_DUV, WbResolved, WbSource},
    params::{DevelopParams, SourceKind},
    settings::{Settings, SettingsStore},
};
use literaw_io::{
    context::{ApplyContextOpts, BUNDLED_PROFILES_JSON, ContextCatalog},
    sidecar::{SidecarWriter, SourceInfo, sidecar_path, update_meta},
};
use literaw_preset::{LibraryDirs, PresetLibrary};
use literaw_retouch::guard::{Rule, resolve};
use literaw_retouch::skin::metrics::SkinMetrics;
use serde_json::{Value, json};

const TONE: ApplyContextOpts = opts(false, false);
const PRESET: ApplyContextOpts = opts(true, false);
const RETOUCH: ApplyContextOpts = opts(false, true);
const BOTH: ApplyContextOpts = opts(true, true);

const fn opts(with_preset: bool, with_retouch: bool) -> ApplyContextOpts {
    ApplyContextOpts {
        with_preset,
        with_retouch,
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    sessions: SessionRegistry,
    writer: Arc<SidecarWriter>,
    source: SourceInfo,
    catalog: ContextCatalog,
    library: PresetLibrary,
    settings: Settings,
}

impl Fixture {
    /// An image that has `context` in its sidecar, or no sidecar.
    fn new(context: Option<&str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("photo.raw");
        fs::write(&image, b"context fixture").unwrap();
        let source = SourceInfo {
            filename: "photo.raw".into(),
            size: 15,
            fast_hash: literaw_core::raw::fast_hash_file(&image).unwrap().0,
            kind: SourceKind::Raw,
            camera: None,
            orientation: None,
            extra: serde_json::Map::new(),
        };
        let writer = Arc::new(SidecarWriter::start());
        if let Some(context) = context {
            update_meta(&writer, &image, &source, |meta| {
                meta.context_id = Some(context.into());
            })
            .unwrap();
        }
        Self {
            library: PresetLibrary::open(dirs(dir.path())),
            settings: SettingsStore::load(dir.path().join("settings.json")).get(),
            catalog: ContextCatalog::load_bundled().unwrap().catalog,
            dir,
            sessions: SessionRegistry::default(),
            writer,
            source,
        }
    }

    fn open(&self) -> Arc<EditSession> {
        open_session(
            &self.sessions,
            &self.writer,
            OpenRequest {
                session_id: "s".into(),
                image_id: "photo".into(),
                image: &self.dir.path().join("photo.raw"),
                source: self.source.clone(),
                view: (
                    Roi {
                        x: 0,
                        y: 0,
                        w: 64,
                        h: 64,
                    },
                    0,
                ),
                stamp: "20270102T000000",
            },
            |_| {},
            |_| {},
            |_| {},
        )
        .unwrap();
        self.sessions.get("s").unwrap()
    }

    fn close(&self) {
        close_session(&self.sessions, &self.writer, "s").unwrap();
    }

    fn apply_with(
        &self,
        session: &EditSession,
        opts: &ApplyContextOpts,
        faces: impl Fn() -> Result<Arc<FaceSet>, IpcError>,
    ) -> Result<Option<u32>, ErrorCode> {
        let (catalog, library) = (&self.catalog, &self.library);
        apply(session, catalog, library, &self.settings, faces, opts).map_err(|e| e.code)
    }

    /// Applies with no face analysis, as in the app before it ran.
    fn apply(
        &self,
        session: &EditSession,
        opts: &ApplyContextOpts,
    ) -> Result<Option<u32>, ErrorCode> {
        self.apply_with(session, opts, || {
            Err(IpcError::new(ErrorCode::InvalidState))
        })
    }
}

fn dirs(root: &std::path::Path) -> LibraryDirs {
    LibraryDirs {
        system_dir: root.join("system"),
        user_dir: root.join("user"),
        packs_dir: root.join("packs"),
    }
}

fn params(session: &EditSession) -> Value {
    session.params().params.0
}

fn layers(session: &EditSession) -> Vec<Value> {
    params(session)["retouch"]["layers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn as_shot(temp_k: f64, tint: f64, source: WbSource) -> WbResolved {
    WbResolved {
        mul: [1.0; 3],
        temp_k,
        tint,
        source,
    }
}

struct Skin;
impl SkinBackend for Skin {
    fn face_skin(&self, face: &Face) -> Option<SkinPlane> {
        (face.face_id.0 != 9).then(|| SkinPlane {
            low_confidence: false,
            ai: json!({
                "task": "face_parts", "classes": ["face_skin"],
                "model": "face_parts@1.0.0", "capability": "full"
            }),
        })
    }
    fn measure(&self, _: &DevelopParams) -> Vec<SkinMetrics> {
        Vec::new()
    }
}

fn faces(ids: &[u64]) -> Arc<FaceSet> {
    let face = |&id: &u64| Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: 0.1,
            y: 0.1,
            w: 0.2,
            h: 0.2,
        },
        score: 0.9,
        presence: None,
        keypoints: Keypoints6([PointN { x: 0.5, y: 0.5 }; 6]),
        landmarks: None,
        iod_px: 200.0,
        face_w_px: 400.0,
        face_h_px: 400.0,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality {
            too_small: false,
            profile: false,
            occluded_partial: false,
            low_light: false,
            cut_by_frame: false,
        },
        roi_passes: 0,
    };
    Arc::new(FaceSet {
        faces: ids.iter().map(face).collect(),
        space: AnalysisSpace {
            width_px_full: 6000,
            height_px_full: 4000,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: Vec::new(),
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings {
            analysis: 0.0,
            detect: 0.0,
            landmarks: 0.0,
            total: 0.0,
        },
    })
}

// TC-INT-CTX-002
#[test]
fn consecutive_applies_have_distinct_entries_and_one_undo_each() {
    let fixture = Fixture::new(Some("graduation"));
    let session = fixture.open();
    let wb = json!({"mode": "custom", "temp_k": 7300, "tint": 17});
    session
        .set_params(&json!({"saturation": 92, "wb": wb}), None, None)
        .unwrap();
    let before = params(&session);

    let ids = [(); 2].map(|()| fixture.apply(&session, &TONE).unwrap());
    let after = params(&session);
    assert_eq!(after["saturation"], 100); // 92 + 5 + 5, cut at the schema limit
    assert_eq!(after["wb"], before["wb"]); // warmth 0
    let history = session.history_list();
    assert_eq!(history.entries.len(), 3);
    for (entry, id) in history.entries[1..].iter().zip(ids) {
        assert_eq!(Some(entry.i), id);
        assert_eq!(entry.source, "auto");
        assert_eq!(entry.label_key, "common.history.context_apply");
        assert_eq!(
            entry.label_params.as_ref().unwrap().0,
            json!({"context_id": "graduation"})
        );
    }

    // At the limit the patch is empty.
    let version = session.version();
    assert_eq!(fixture.apply(&session, &TONE), Ok(None));
    assert_eq!(session.history_list(), history);
    assert_eq!(session.version(), version);

    session.undo().unwrap();
    assert_eq!(params(&session)["saturation"], 97);
    session.undo().unwrap();
    assert_eq!(params(&session), before);
    session.redo().unwrap();
    session.redo().unwrap();
    fixture.close();
    assert_eq!(params(&fixture.open()), after);
}

// TC-INT-CTX-002: the base is as-shot, not the current WB, so a second apply does not add up.
#[test]
fn warmth_starts_from_the_as_shot_wb() {
    let fixture = Fixture::new(Some("wedding"));
    let session = fixture.open();
    session
        .set_params(
            &json!({"wb": {"mode": "custom", "temp_k": 3800, "tint": 23}}),
            None,
            None,
        )
        .unwrap();
    let before = params(&session);
    // No settled frame yet: the as-shot WB is unknown.
    assert_eq!(fixture.apply(&session, &TONE), Err(ErrorCode::InvalidState));
    assert_eq!(params(&session), before);

    // 1e6 / 5200 - 3 mired = 5282.4 K, in steps of 50 K.
    session.set_as_shot_wb(as_shot(5200.0, 7.4, WbSource::AsShot));
    for saturation in [-3, -6] {
        fixture.apply(&session, &TONE).unwrap().unwrap();
        let after = params(&session);
        assert_eq!(
            after["wb"],
            json!({"mode": "custom", "temp_k": 5300, "tint": 7})
        );
        assert_eq!(after["saturation"], saturation);
    }
    session.undo().unwrap();
    session.undo().unwrap();
    assert_eq!(params(&session), before);

    // A file without WB: D65, as P05 resolves it.
    let (temp_k, duv) = literaw_color::cct::cct_duv_from_xy(literaw_color::primaries::D65_XY);
    let tint = duv / TINT_TO_DUV;
    session.set_as_shot_wb(as_shot(temp_k, tint, WbSource::AsShotFallbackD65));
    fixture.apply(&session, &TONE).unwrap().unwrap();
    let wb = &params(&session)["wb"];
    let expected = (1e6 / (1e6 / temp_k - 3.0) / 50.0).round() * 50.0;
    assert_eq!(wb["temp_k"].as_f64(), Some(expected));
    assert_eq!(wb["tint"].as_f64(), Some(tint.round()));
}

// TC-INT-CTX-002
#[test]
fn a_part_that_cannot_be_built_changes_nothing() {
    let fixture = Fixture::new(Some("graduation"));
    let session = fixture.open();
    session
        .set_params(&json!({"saturation": 10}), None, None)
        .unwrap();
    let state = || (params(&session), session.history_list(), session.version());
    let before = state();

    // No pack, no skin analysis, no face analysis, no face, no usable face.
    assert_eq!(
        fixture.apply(&session, &PRESET),
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        fixture.apply_with(&session, &RETOUCH, || Ok(faces(&[1]))),
        Err(ErrorCode::InvalidState)
    );
    session.set_skin_backend(Arc::new(Skin));
    assert_eq!(
        fixture.apply(&session, &RETOUCH),
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        fixture.apply_with(&session, &RETOUCH, || Err(IpcError::new(ErrorCode::NoFace))),
        Err(ErrorCode::NoFace)
    );
    assert_eq!(
        fixture.apply_with(&session, &RETOUCH, || Ok(faces(&[9]))),
        Err(ErrorCode::NoFace)
    );
    assert_eq!(state(), before);
    fixture.close();
    let saved = fs::read(sidecar_path(&fixture.dir.path().join("photo.raw"))).unwrap();
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["history"]["entries"].as_array().unwrap().len(), 1);
    assert_eq!(saved["params"], before.0);
}

// TC-INT-CTX-002: no context, a removed one, and the U07 suggestion of a new image.
#[test]
fn resolves_the_context_like_the_selector() {
    for context in [None, Some("removed")] {
        let fixture = Fixture::new(context);
        let session = fixture.open();
        assert_eq!(fixture.apply(&session, &TONE), Err(ErrorCode::InvalidState));
        assert!(session.history_list().entries.is_empty());
    }
    let mut fixture = Fixture::new(None);
    let store = SettingsStore::load(fixture.dir.path().join("settings.json"));
    store
        .apply_patch(&json!({"context": {"suggested_profiles": ["male"]}}))
        .unwrap();
    fixture.settings = store.get();
    let session = fixture.open();
    fixture.apply(&session, &TONE).unwrap().unwrap();
    assert_eq!(
        session.history_list().entries[0]
            .label_params
            .as_ref()
            .unwrap()
            .0,
        json!({"context_id": "mens"})
    );
}

// TC-INT-CTX-002: an edit made while the candidate is built is kept, and the deltas count once.
#[test]
fn an_edit_during_the_build_is_not_overwritten() {
    let fixture = Fixture::new(Some("graduation"));
    let session = fixture.open();
    session.set_skin_backend(Arc::new(Skin));
    let calls = Cell::new(0);
    // `faces` runs in the middle of the build; the first `edits` calls change the image.
    let apply = |edits: i32| {
        calls.set(0);
        fixture.apply_with(&session, &RETOUCH, || {
            calls.set(calls.get() + 1);
            if calls.get() <= edits {
                let value = 20 + calls.get();
                session
                    .set_params(&json!({"vibrance": value}), None, None)
                    .unwrap();
            }
            Ok(faces(&[1]))
        })
    };
    apply(1).unwrap().unwrap();
    assert_eq!(calls.get(), 2);
    assert_eq!(params(&session)["vibrance"], 21);
    assert_eq!(params(&session)["saturation"], 5);

    // Edits that never stop: refused, with the edits kept.
    session
        .set_params(&json!({"vibrance": 0}), None, None)
        .unwrap();
    assert_eq!(apply(i32::MAX), Err(ErrorCode::InvalidState));
    assert_eq!(params(&session)["vibrance"], 20 + calls.get());
    assert_eq!(params(&session)["saturation"], 5);
}

// TC-INT-CTX-003: REQ-L04-06. `faces` fails here, so it must not be asked.
#[test]
fn level_zero_keeps_the_existing_retouch() {
    for context in ["street", "product"] {
        let fixture = Fixture::new(Some(context));
        let session = fixture.open();
        let layer = json!([{"id": "existing", "type": "future_layer", "params": {}}]);
        session
            .set_params(&json!({"retouch": {"layers": layer}}), None, None)
            .unwrap();
        let before = layers(&session);
        assert_eq!(before.len(), 1);
        fixture.apply(&session, &RETOUCH).unwrap().unwrap();
        assert_eq!(layers(&session), before, "{context}");
    }
}

// TC-INT-CTX-003: REQ-L04-07, -08, -09.
#[test]
fn corporate_retouch_keeps_the_tone_and_never_warps() {
    let fixture = Fixture::new(Some("corporate"));
    let session = fixture.open();
    session.set_skin_backend(Arc::new(Skin));
    let by_hand = json!({
        "id": "hand", "type": "skin_tone", "auto": false,
        "params": {"preset": "cream", "amount": 90, "apply_to": "all_skin"},
        "face_ref": {"faceId": format!("{:016x}", 1), "bboxNorm": [0.1, 0.1, 0.2, 0.2]}
    });
    session
        .set_params(&json!({"retouch": {"layers": [by_hand]}}), None, None)
        .unwrap();
    let hand = layers(&session)[0].clone();

    fixture
        .apply_with(&session, &RETOUCH, || Ok(faces(&[1, 2])))
        .unwrap()
        .unwrap();
    let all = layers(&session);
    // The manual layer is above the ceiling; it stays, R06 only warns.
    assert!(all.contains(&hand));
    let auto: Vec<_> = all.iter().filter(|l| l["auto"] == true).collect();
    assert_eq!(auto.len(), 2);
    for layer in auto {
        assert_eq!(layer["type"], "skin_smooth");
        assert_eq!(layer["params"]["amount"], 10);
    }
    assert_eq!(session.history_list().entries.len(), 2);
    session.undo().unwrap();
    assert_eq!(layers(&session), [hand]);

    let context = |id: &str| {
        let profile = fixture.catalog.get(id).unwrap();
        resolve(id, profile.retouch_value(), None).context
    };
    let corporate = context("corporate");
    assert!((corporate.max_delta_l - 4.0).abs() < f32::EPSILON);
    assert!(corporate.rules_enabled[&Rule::G07] && corporate.rules_enabled[&Rule::G11]);
    assert!(corporate.rules_enabled[&Rule::G06]);
    assert!(!context("night_neon").rules_enabled[&Rule::G06]);
}

// TC-INT-CTX-003: smoothing is cut to the cap of the level (45 -> 35 at level 2).
#[test]
fn retouch_uses_the_level_and_smoothing_of_the_profile() {
    let fixture = Fixture::new(Some("prewedding"));
    let session = fixture.open();
    session.set_skin_backend(Arc::new(Skin));
    session.set_as_shot_wb(as_shot(5200.0, 0.0, WbSource::AsShot));
    for _ in 0..2 {
        fixture
            .apply_with(&session, &RETOUCH, || Ok(faces(&[1])))
            .unwrap()
            .unwrap();
        // The second apply replaces the automatic layers.
        let made = layers(&session);
        let of = |kind: &str| made.iter().find(|l| l["type"] == kind).unwrap();
        assert_eq!(made.len(), 3, "{made:?}");
        assert_eq!(of("skin_smooth")["params"]["amount"], 35);
        assert_eq!(of("skin_redness")["params"]["amount"], 20);
        assert_eq!(of("skin_even")["params"]["amount"], 30);
    }
}

// TC-INT-CTX-002: the preset runs on the tone of the context and wins on the same leaf; with
// retouch it is still one entry.
#[test]
fn preset_and_retouch_join_the_tone_in_one_entry() {
    let mut fixture = Fixture::new(Some("mens"));
    install_pack(&mut fixture);
    let session = fixture.open();
    session.set_skin_backend(Arc::new(Skin));
    session
        .set_params(&json!({"tone": {"contrast": 30}}), None, None)
        .unwrap();
    let before = params(&session);

    fixture
        .apply_with(&session, &BOTH, || Ok(faces(&[1])))
        .unwrap()
        .unwrap();
    let after = params(&session);
    // 30 + 5 = 35, then 80 % of the way to the preset's 10. Amount 80 is its default.
    assert_eq!(after["tone"]["contrast"], 15);
    assert_eq!(after["saturation"], -3);
    assert_eq!(layers(&session)[0]["params"]["amount"], 15);
    assert_eq!(session.history_list().entries.len(), 2);
    session.undo().unwrap();
    assert_eq!(params(&session), before);

    // Only the tone without the option.
    fixture.apply(&session, &TONE).unwrap().unwrap();
    assert_eq!(params(&session)["tone"]["contrast"], 35);
}

/// The verified test pack of `context_selection.rs` (same bytes, same static signature), and a
/// `mens` profile that recommends from it: the bundled profiles wait for the real pack.
fn install_pack(fixture: &mut Fixture) {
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
    use sha2::{Digest as _, Sha256};
    use zip::{ZipWriter, write::SimpleFileOptions};

    let root = fixture.dir.path().to_owned();
    let pack = root.join("test.literaw-pack");
    let mut zip = ZipWriter::new(fs::File::create(&pack).unwrap());
    let mut files = Vec::new();
    for (id, skin) in [("fit", 75), ("weak", 40), ("fit_two", 65)] {
        let bytes = serde_json::to_vec(&json!({
            "schema_version": 1, "id": id, "version": "1.0.0", "name": {"vi": id},
            "context": ["mens"], "skin_protect": skin, "amount_default": 80, "groups": ["tone"],
            "params_schema_version": 2, "params": {"tone": {"contrast": 10}},
            "provenance": {"source": "internal", "bap_report": "test"}
        }))
        .unwrap();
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
    for (name, bytes) in [
        ("pack.json", serde_json::to_vec(&manifest).unwrap()),
        ("pack.sig", SIGNATURE.to_vec()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    drop(zip.finish().unwrap());

    let mut data: Value = serde_json::from_str(BUNDLED_PROFILES_JSON).unwrap();
    for profile in data["profiles"].as_array_mut().unwrap() {
        if profile["id"] == "mens" {
            profile["presets"]["recommended"] = json!(["missing", "weak", "fit_two", "fit"]);
        }
    }
    fixture.catalog = ContextCatalog::load_str(&data.to_string()).unwrap().catalog;
    fixture.library = PresetLibrary::open_with_keys(dirs(&root), &[KEY]);
    fixture
        .library
        .import_pack(&pack, false, &root.join("luts"))
        .unwrap();
    let mens = fixture.catalog.get("mens").unwrap();
    assert_eq!(order::recommended(&fixture.library, mens)[0], "fit_two");
}
