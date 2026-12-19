//! TC-INT-IO-012: paste settings across 200 images; every sidecar is correct (AC-P13-21).
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use literaw_core::params::SourceKind;
use literaw_io::sidecar::{
    PatchOp, SidecarWriter, SourceInfo, apply_batch_patch, load, sidecar_path,
};
use serde_json::{Map, json};

const HASH: &str = "b3:11111111111111111111111111111111";

fn source(i: usize) -> SourceInfo {
    SourceInfo {
        filename: format!("IMG {i:04}.RAF"),
        size: 1,
        fast_hash: HASH.to_owned(),
        kind: SourceKind::Raw,
        camera: None,
        orientation: None,
        extra: Map::new(),
    }
}

// TC-INT-IO-012
#[test]
fn paste_to_200_images_writes_every_sidecar() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sync200");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let writer = SidecarWriter::start();
    let image = |i: usize| dir.join(source(i).filename);

    // Every other image already has its own edit, which the paste must keep.
    for i in (0..200).step_by(2) {
        let doc = json!({
            "$schema": "https://literaw.app/schema/sidecar/3.json",
            "schema_version": 3,
            "process_version": 1,
            "app": { "name": "LiteRAW Studio", "version": "0.1.0" },
            "source": source(i),
            "params": { "exposure": { "ev": 0.5 } }
        });
        std::fs::write(sidecar_path(&image(i)), serde_json::to_vec(&doc).unwrap()).unwrap();
    }

    let patch = vec![PatchOp::Add {
        path: "/params/tone/shadows".to_owned(),
        value: json!(25),
    }];
    for i in 0..200 {
        apply_batch_patch(&writer, &image(i), &source(i), patch.clone(), "B1").unwrap();
    }

    for i in 0..200 {
        let doc = load(&sidecar_path(&image(i)), HASH, 1)
            .unwrap()
            .unwrap()
            .doc;
        assert_eq!(doc.source.filename, source(i).filename);
        assert_eq!(doc.params.tone.shadows, 25, "image {i}");
        let ev = if i % 2 == 0 { 0.5 } else { 0.0 };
        let got = f64::from(doc.params.exposure.ev);
        assert!((got - ev).abs() < 1e-6, "image {i}: ev {got}");
        assert_eq!(doc.meta.last_batch_id.as_deref(), Some("B1"));
        assert_eq!(doc.history.len(), 1);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
