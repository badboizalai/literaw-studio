//! TC-UNIT-SIDE-014: Snapshot CRUD, limit 20, restore as History entry, and "Về ảnh gốc" reset.

use std::time::Instant;

use literaw_core::params::{DevelopParams, SourceKind};
use literaw_io::sidecar::{
    EntrySource, Flag, MAX_SNAPSHOTS, Meta, RESET_ALL_LABEL, RecordResult, SNAPSHOT_RESTORE_LABEL,
    SidecarDoc, SnapshotError, SourceInfo,
};
use serde_json::{Value, json};

fn fresh_doc(kind: SourceKind) -> SidecarDoc {
    let source = SourceInfo {
        filename: "IMG_0001.CR3".to_owned(),
        size: 12_345,
        fast_hash: "0123456789abcdef".to_owned(),
        kind,
        camera: None,
        orientation: None,
        extra: serde_json::Map::new(),
    };
    SidecarDoc {
        raw: Value::Object(serde_json::Map::new()),
        schema_version_on_disk: literaw_io::sidecar::SIDECAR_SCHEMA_VERSION,
        process_version: 1,
        source,
        meta: Meta::default(),
        params: DevelopParams::defaults_for(kind),
        history: literaw_io::sidecar::History::default(),
        snapshots: Vec::new(),
    }
}

// TC-UNIT-SIDE-014
#[test]
fn tc_unit_side_014_snapshot_limit_20_and_crud() {
    let mut doc = fresh_doc(SourceKind::Raw);

    // Empty name is rejected.
    assert!(matches!(
        doc.create_snapshot("   "),
        Err(SnapshotError::EmptyName)
    ));

    // Create 20 snapshots.
    let mut ids = Vec::new();
    for idx in 1..=MAX_SNAPSHOTS {
        doc.params.exposure.ev = f32::from(u16::try_from(idx).unwrap()) * 0.1;
        let snap = doc
            .create_snapshot(&format!("Snap {idx}"))
            .expect("within limit");
        ids.push(snap.id.clone());
    }
    assert_eq!(doc.list_snapshots().len(), 20);

    // 21st snapshot must fail with LimitExceeded { max: 20 }.
    let err = doc
        .create_snapshot("Snap 21")
        .expect_err("21st snapshot must fail");
    assert!(matches!(err, SnapshotError::LimitExceeded { max: 20 }));

    // Rename snapshot 3.
    doc.rename_snapshot(&ids[2], "Warm Portrait")
        .expect("rename");
    assert_eq!(doc.list_snapshots()[2].name, "Warm Portrait");
    assert!(matches!(
        doc.rename_snapshot(&ids[2], ""),
        Err(SnapshotError::EmptyName)
    ));
    assert!(matches!(
        doc.rename_snapshot("nonexistent", "X"),
        Err(SnapshotError::NotFound(_))
    ));

    // Delete snapshot 20 → now 19, can create another.
    doc.delete_snapshot(&ids[19]).expect("delete");
    assert_eq!(doc.list_snapshots().len(), 19);
    assert!(matches!(
        doc.delete_snapshot(&ids[19]),
        Err(SnapshotError::NotFound(_))
    ));
    doc.create_snapshot("Snap 20b").expect("room freed");
    assert_eq!(doc.list_snapshots().len(), 20);
}

// TC-UNIT-SIDE-014
#[test]
fn tc_unit_side_014_restore_snapshot_is_undoable_history_entry() {
    let mut doc = fresh_doc(SourceKind::Raw);
    let t0 = Instant::now();

    // Create 3 snapshots with distinct states (including root sections masks/heal).
    doc.params.exposure.ev = 0.5;
    doc.create_snapshot("Snap 1").unwrap();

    doc.params.exposure.ev = 1.0;
    doc.params.tone.contrast = 15;
    doc.create_snapshot("Snap 2").unwrap();

    doc.params.exposure.ev = -0.75;
    doc.params.tone.contrast = 25;
    doc.params.masks = vec![json!({"id": "m1", "kind": "radial", "opacity": 0.8})];
    let snap3_params = doc.params.clone();
    let snap3_id = doc.create_snapshot("Snap 3").unwrap().id.clone();

    // Edit further after snapshot 3.
    doc.params.exposure.ev = 2.0;
    doc.params.tone.contrast = -10;
    doc.params.masks.clear();
    let before_restore = doc.params.clone();

    // Restore snapshot 3.
    let res = doc.restore_snapshot(&snap3_id, t0).expect("restore");
    assert_eq!(res, RecordResult::Appended);
    assert_eq!(doc.params, snap3_params);
    assert_eq!(doc.history.len(), 1);
    let entry = doc.history.entries.back().expect("history entry");
    assert_eq!(entry.source, EntrySource::Snapshot);
    assert_eq!(entry.label_key, SNAPSHOT_RESTORE_LABEL);

    // Undo restores the state right before snapshot restore.
    assert!(doc.undo().expect("undo"));
    assert_eq!(doc.params, before_restore);

    // Redo restores snapshot 3 again.
    assert!(doc.redo().expect("redo"));
    assert_eq!(doc.params, snap3_params);

    // Unknown snapshot id returns NotFound.
    assert!(matches!(
        doc.restore_snapshot("missing", t0),
        Err(SnapshotError::NotFound(_))
    ));
}

// TC-UNIT-SIDE-014
#[test]
fn tc_unit_side_014_reset_to_original_is_undoable_and_keeps_snapshots_and_meta() {
    let mut doc = fresh_doc(SourceKind::Raw);
    let t0 = Instant::now();

    // Populate meta, params, and a snapshot.
    doc.meta.rating = Some(5);
    doc.meta.flag = Some(Flag::Pick);
    doc.meta.keywords = vec!["portrait".to_owned()];
    doc.params.exposure.ev = 1.5;
    doc.params.tone.highlights = -40;
    doc.params.masks = vec![json!({"id": "m1", "kind": "brush"})];
    doc.create_snapshot("Before Reset").unwrap();

    let edited_params = doc.params.clone();
    let saved_meta = doc.meta.clone();
    let saved_snapshots = doc.snapshots.clone();

    // "Về ảnh gốc" (REQ-P13-22).
    let res = doc.reset_to_original(t0).expect("reset");
    assert_eq!(res, RecordResult::Appended);
    assert_eq!(doc.params, DevelopParams::defaults_for(SourceKind::Raw));
    assert_eq!(doc.meta, saved_meta);
    assert_eq!(doc.snapshots, saved_snapshots);
    assert_eq!(doc.history.len(), 1);
    let entry = doc.history.entries.back().expect("history entry");
    assert_eq!(entry.source, EntrySource::Reset);
    assert_eq!(entry.label_key, RESET_ALL_LABEL);

    // Undo brings back the edited params.
    assert!(doc.undo().expect("undo"));
    assert_eq!(doc.params, edited_params);
    assert_eq!(doc.meta, saved_meta);
    assert_eq!(doc.snapshots, saved_snapshots);

    // Round-trip serialization preserves snapshots.
    let val = doc.to_value().expect("to_value");
    let reloaded = SidecarDoc::from_value(val).expect("from_value");
    assert_eq!(reloaded.snapshots, saved_snapshots);
}

// TC-UNIT-FX-011
#[test]
fn old_effects_snapshot_defaults_and_round_trips_unknown_leaves() {
    let mut doc = fresh_doc(SourceKind::Raw);
    doc.params.effects.vignette.amount = -18;
    doc.params.effects.glow.amount = 25;
    let id = doc.create_snapshot("Old effects").unwrap().id.clone();
    let mut legacy = doc.to_value().unwrap();
    let snapshot_params = &legacy["snapshots"][0]["state"]["params"];
    assert_eq!(
        snapshot_params,
        &json!({"effects": {"vignette": {"amount": -18}, "glow": {"amount": 25}}})
    );

    let mut loaded = SidecarDoc::from_value(legacy.clone()).unwrap();
    loaded.restore_snapshot(&id, Instant::now()).unwrap();
    let effects = serde_json::to_value(&loaded.params.effects).unwrap();
    assert_eq!(effects["grain"]["seed"], 0);
    assert_eq!(effects["vignette"]["amount"], -18);
    assert_eq!(effects["vignette"]["highlights"], 0);
    assert_eq!(effects["glow"]["amount"], 25);
    assert_eq!(effects["glow"]["mode"], "bloom");

    legacy["snapshots"][0]["state"]["params"]["effects"]["glow"]["future_glow"] = json!(true);
    let saved = SidecarDoc::from_value(legacy.clone())
        .unwrap()
        .to_value()
        .unwrap();
    assert_eq!(saved["snapshots"], legacy["snapshots"]);
}
