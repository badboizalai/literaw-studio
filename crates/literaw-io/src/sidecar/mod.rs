//! SPEC-P13 sidecar `<image>.literaw.json`: document types, migrations, schema and atomic writes.
mod doc;
mod history;
mod load;
mod lock;
mod migrate;
mod schema;
mod snapshot;
mod write;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use literaw_core::params::{DevelopParams, SourceKind};
use serde_json::{Map, Value, json};

pub use doc::*;
pub use history::{
    COALESCE_WINDOW, HISTORY_MIN_ENTRIES, HISTORY_PERSIST_DEFAULT, HISTORY_PERSIST_MAX,
    HISTORY_RAM_BYTES, ParamChangeLite, PatchError, RecordResult, apply_ops, inverse_ops,
    ops_from_change,
};
pub use load::{LoadWarning, Loaded, MAX_SIDECAR_BYTES, Recovered, load, load_recovering};
pub use lock::{
    FileSoftLock, LOCK_HEARTBEAT_INTERVAL, LOCK_SUFFIX, LOCK_TTL, LockClock, LockError, LockGuard,
    LockInfo, SoftLock, SystemLockClock, lock_path,
};
pub use migrate::*;
pub use schema::{SIDECAR_SCHEMA_JSON, SIDECAR_SCHEMA_VERSION};
pub use snapshot::{MAX_SNAPSHOTS, RESET_ALL_LABEL, SNAPSHOT_RESTORE_LABEL, SnapshotError};
pub use write::{
    AUTOSAVE_DEBOUNCE, AUTOSAVE_MAX_WAIT, ORPHAN_TMP_AGE, SIDECAR_SUFFIX, SidecarState,
    SidecarWriter, WRITER_IO_THREADS, WritePolicy, WriteReport, WriterClock, backup_path,
    sidecar_path, sweep_temp, write_atomic,
};

/// History entry `label_key` recorded for batch paste/sync operations (REQ-P13-41).
pub const BATCH_PASTE_LABEL_KEY: &str = "common.history.paste_settings";
const BATCH_FLUSH_TIMEOUT: Duration = Duration::from_secs(5);

/// Result of [`undo_batch`] for a single image (REQ-P13-42).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoBatchOutcome {
    /// Image belonged to `batch_id` and was restored to its pre-batch params.
    Restored,
    /// Image was edited or patched by another batch after `batch_id`; left untouched.
    EditedAfterBatch,
    /// Image has no sidecar or has no `meta.last_batch_id`.
    NotInBatch,
}

/// Applies `patch` to `image`'s sidecar and atomically writes params, `meta.last_batch_id`, and
/// one History entry (`batch_id`, `label_key = common.history.paste_settings`) in a single write
/// through `writer` (REQ-P13-41).
///
/// # Errors
/// Returns [`SidecarError`] if `batch_id`/`patch` is invalid, loading fails (including
/// [`SidecarError::Newer`]), the patch cannot be applied cleanly, or writing fails.
pub fn apply_batch_patch(
    writer: &SidecarWriter,
    image: &Path,
    source: &SourceInfo,
    patch: Vec<PatchOp>,
    batch_id: &str,
) -> Result<WriteReport, SidecarError> {
    if batch_id.is_empty() {
        return Err(SidecarError::Corrupt("empty batch_id"));
    }
    if patch.is_empty() {
        return Err(SidecarError::Corrupt("empty batch patch"));
    }

    let mut doc = match load(&sidecar_path(image), &source.fast_hash, source.size)? {
        Some(loaded) => loaded.doc,
        None => fresh_doc(source)?,
    };

    let mut clean = params_as_doc_value(&doc);
    apply_ops(&mut clean, &patch, true).map_err(|e| patch_err_to_sidecar(&e))?;
    doc.params = params_from_doc_value(&clean, doc.source.kind)?;

    let head = doc.history.head();
    doc.history.entries.truncate(head);
    let next_i = doc
        .history
        .entries
        .iter()
        .map(|e| e.i)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(1);
    doc.history.entries.push_back(HistoryEntry {
        i: next_i,
        t: now_rfc3339_utc(),
        label_key: BATCH_PASTE_LABEL_KEY.to_owned(),
        label_params: None,
        source: EntrySource::Ui,
        coalesce_key: None,
        batch_id: Some(batch_id.to_owned()),
        patch,
        extra: Map::new(),
        last_update: None,
        approx_bytes: 0,
    });
    doc.history.head = doc.history.entries.len();
    doc.history = doc.history.persisted_history(HISTORY_PERSIST_DEFAULT);
    doc.meta.last_batch_id = Some(batch_id.to_owned());

    write_doc_immediate(writer, image, &doc)
}

/// Undoes batch `batch_id` on `image` if and only if its sidecar was last modified by `batch_id`
/// (REQ-P13-42). Images edited afterwards are left untouched and report
/// [`UndoBatchOutcome::EditedAfterBatch`].
///
/// # Errors
/// Returns [`SidecarError`] if loading fails (including [`SidecarError::Newer`]) or writing fails.
pub fn undo_batch(
    writer: &SidecarWriter,
    image: &Path,
    fast_hash: &str,
    size: u64,
    batch_id: &str,
) -> Result<UndoBatchOutcome, SidecarError> {
    if batch_id.is_empty() {
        return Ok(UndoBatchOutcome::NotInBatch);
    }

    let Some(loaded) = load(&sidecar_path(image), fast_hash, size)? else {
        return Ok(UndoBatchOutcome::NotInBatch);
    };
    let mut doc = loaded.doc;

    match doc.meta.last_batch_id.as_deref() {
        None => return Ok(UndoBatchOutcome::NotInBatch),
        Some(id) if id != batch_id => return Ok(UndoBatchOutcome::EditedAfterBatch),
        Some(_) => {}
    }

    let head = doc.history.head();
    let Some(tip) = head
        .checked_sub(1)
        .and_then(|idx| doc.history.entries.get(idx))
    else {
        return Ok(UndoBatchOutcome::EditedAfterBatch);
    };
    if tip.batch_id.as_deref() != Some(batch_id) {
        return Ok(UndoBatchOutcome::EditedAfterBatch);
    }

    let inv = inverse_ops(&tip.patch);
    let mut clean = params_as_doc_value(&doc);
    match apply_ops(&mut clean, &inv, true) {
        Ok(()) => {}
        Err(PatchError::OldMismatch(_)) => return Ok(UndoBatchOutcome::EditedAfterBatch),
        Err(PatchError::Path(_)) => return Err(SidecarError::Corrupt("patch path")),
    }
    doc.params = params_from_doc_value(&clean, doc.source.kind)?;

    let _ = doc.history.undo();
    doc.meta.last_batch_id = doc
        .history
        .head()
        .checked_sub(1)
        .and_then(|idx| doc.history.entries.get(idx))
        .and_then(|entry| entry.batch_id.clone());

    let _ = write_doc_immediate(writer, image, &doc)?;
    Ok(UndoBatchOutcome::Restored)
}

fn fresh_doc(source: &SourceInfo) -> Result<SidecarDoc, SidecarError> {
    if source.filename.is_empty() || source.filename.contains(['/', '\\', ':']) {
        return Err(SidecarError::Corrupt("source.filename is not a basename"));
    }
    Ok(SidecarDoc {
        raw: json!({
            "app": {
                "name": "LiteRAW Studio",
                "version": env!("CARGO_PKG_VERSION"),
            }
        }),
        schema_version_on_disk: SIDECAR_SCHEMA_VERSION,
        process_version: 1,
        source: source.clone(),
        meta: Meta::default(),
        params: DevelopParams::defaults_for(source.kind),
        history: History::default(),
        snapshots: Vec::new(),
    })
}

fn params_as_doc_value(doc: &SidecarDoc) -> Value {
    let mut sparse = doc.params.to_sparse_json(doc.source.kind);
    let mut root = Map::new();
    for key in doc::ROOT_SECTIONS {
        if let Some(v) = sparse.as_object_mut().and_then(|m| m.remove(key)) {
            root.insert(key.to_owned(), v);
        }
    }
    root.insert("params".to_owned(), sparse);
    Value::Object(root)
}

fn params_from_doc_value(val: &Value, kind: SourceKind) -> Result<DevelopParams, SidecarError> {
    let mut sparse = match val.get("params") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(_) => return Err(SidecarError::Corrupt("params")),
    };
    for key in doc::ROOT_SECTIONS {
        if sparse.contains_key(key) {
            return Err(SidecarError::Corrupt("root section inside params"));
        }
        if let Some(v) = val.get(key) {
            sparse.insert(key.to_owned(), v.clone());
        }
    }
    let params = DevelopParams::from_sparse_json(&Value::Object(sparse), kind)?;
    for owner in params.masks.iter().chain(&params.retouch.layers) {
        ai_owner(owner)?;
    }
    Ok(params)
}

fn write_doc_immediate(
    writer: &SidecarWriter,
    image: &Path,
    doc: &SidecarDoc,
) -> Result<WriteReport, SidecarError> {
    let mut bytes = serde_json::to_vec_pretty(&doc.to_value()?)?;
    bytes.push(b'\n');
    writer.submit(image, Arc::new(bytes), WritePolicy::Immediate);
    writer.flush(image, BATCH_FLUSH_TIMEOUT)
}

fn patch_err_to_sidecar(err: &PatchError) -> SidecarError {
    match err {
        PatchError::Path(_) => SidecarError::Corrupt("patch path"),
        PatchError::OldMismatch(_) => SidecarError::Corrupt("patch old mismatch"),
    }
}

fn now_rfc3339_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let sod = secs % 86_400;
    let hour = sod / 3_600;
    let min = (sod % 3_600) / 60;
    let sec = sod % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = u64::try_from(z.rem_euclid(146_097)).unwrap_or(0);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).unwrap_or(0) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod batch_tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use literaw_core::params::SourceKind;
    use serde::{Deserialize, Serialize};
    use serde_json::{Map, Value, json};

    use super::*;

    const PARAMS_SCHEMA: &str = include_str!(
        "../../../../specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json"
    );
    const HASH_1: &str = "b3:11111111111111111111111111111111";
    const HASH_2: &str = "b3:22222222222222222222222222222222";
    const HASH_3: &str = "b3:33333333333333333333333333333333";
    const HASH_4: &str = "b3:44444444444444444444444444444444";
    const SIZE: u64 = 12_345_678;

    struct TmpDir(PathBuf);

    impl TmpDir {
        fn new(tag: &str) -> Self {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("literaw-batch-{}-{tag}-{n}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn source_info(filename: &str, hash: &str) -> SourceInfo {
        SourceInfo {
            filename: filename.to_owned(),
            size: SIZE,
            fast_hash: hash.to_owned(),
            kind: SourceKind::Raw,
            camera: None,
            orientation: None,
            extra: Map::new(),
        }
    }

    fn test_writer() -> SidecarWriter {
        SidecarWriter::new(Arc::new(|| Duration::ZERO))
    }

    fn assert_schema_valid(val: &Value) {
        let params: Value = serde_json::from_str(PARAMS_SCHEMA).unwrap();
        let id = params["$id"].as_str().unwrap().to_owned();
        let registry = jsonschema::Registry::new()
            .add(id, params)
            .unwrap()
            .prepare()
            .unwrap();
        let root: Value = serde_json::from_str(SIDECAR_SCHEMA_JSON).unwrap();
        let validator = jsonschema::options()
            .with_registry(&registry)
            .build(&root)
            .unwrap();
        let errors: Vec<String> = validator.iter_errors(val).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "schema errors: {errors:#?}");
    }

    fn write_existing(image: &Path, source: &SourceInfo, shadows: i32) {
        let doc = json!({
            "$schema": "https://literaw.app/schema/sidecar/3.json",
            "schema_version": 3,
            "process_version": 1,
            "app": { "name": "LiteRAW Studio", "version": "0.1.0" },
            "source": source,
            "params": { "tone": { "shadows": shadows } }
        });
        std::fs::write(
            sidecar_path(image),
            serde_json::to_vec_pretty(&doc).unwrap(),
        )
        .unwrap();
    }

    fn assert_batch_applied(img: &Path, hash: &str, batch_id: &str, expected_shadows: i16) {
        let raw: Value =
            serde_json::from_slice(&std::fs::read(sidecar_path(img)).unwrap()).unwrap();
        assert_schema_valid(&raw);
        assert_eq!(raw["schema_version"], 3);
        assert_eq!(raw["meta"]["last_batch_id"], batch_id);

        let loaded = load(&sidecar_path(img), hash, SIZE).unwrap().unwrap();
        assert_eq!(loaded.doc.params.tone.shadows, expected_shadows);
        assert_eq!(loaded.doc.meta.last_batch_id.as_deref(), Some(batch_id));
        assert_eq!(loaded.doc.history.len(), 1);
        assert_eq!(loaded.doc.history.head(), 1);
        let entry = &loaded.doc.history.entries[0];
        assert_eq!(entry.batch_id.as_deref(), Some(batch_id));
        assert_eq!(entry.label_key, BATCH_PASTE_LABEL_KEY);
    }

    fn load_doc(img: &Path, hash: &str) -> SidecarDoc {
        load(&sidecar_path(img), hash, SIZE).unwrap().unwrap().doc
    }

    // TC-UNIT-SIDE-026 (AC-P13-27): batch B1 on 3 images, B2 on 3rd; undo B1 restores 2 and reports
    // edited_after_batch for the 3rd; single atomic write with meta.last_batch_id + 1 history entry.
    #[test]
    fn batch_patch_and_undo_across_three_images() {
        let dir = TmpDir::new("three");
        let writer = test_writer();

        let (img1, src1) = (
            dir.0.join("IMG_0001.RAF"),
            source_info("IMG_0001.RAF", HASH_1),
        );
        let (img2, src2) = (
            dir.0.join("IMG_0002.RAF"),
            source_info("IMG_0002.RAF", HASH_2),
        );
        let (img3, src3) = (
            dir.0.join("IMG_0003.RAF"),
            source_info("IMG_0003.RAF", HASH_3),
        );
        let img4 = dir.0.join("IMG_0004.RAF");
        write_existing(&img2, &src2, 10);
        write_existing(&img3, &src3, 20);

        let (b1, b2) = ("01J9BATCH00000000000000001", "01J9BATCH00000000000000002");
        let add_35 = vec![PatchOp::Add {
            path: "/params/tone/shadows".into(),
            value: json!(35),
        }];
        let rep = |old, val| {
            vec![PatchOp::Replace {
                path: "/params/tone/shadows".into(),
                value: json!(val),
                old: json!(old),
            }]
        };

        assert!(
            apply_batch_patch(&writer, &img1, &src1, add_35, b1)
                .unwrap()
                .wrote
        );
        let r2 = apply_batch_patch(&writer, &img2, &src2, rep(10, 35), b1).unwrap();
        assert!(r2.wrote && r2.made_bak);
        assert!(
            apply_batch_patch(&writer, &img3, &src3, rep(20, 35), b1)
                .unwrap()
                .wrote
        );

        for (img, hash) in [(&img1, HASH_1), (&img2, HASH_2), (&img3, HASH_3)] {
            assert_batch_applied(img, hash, b1, 35);
        }

        // Image 3 is edited further by batch B2.
        apply_batch_patch(&writer, &img3, &src3, rep(35, 60), b2).unwrap();
        let img3_bytes_before_undo = std::fs::read(sidecar_path(&img3)).unwrap();

        let undo = |img: &Path, hash, bid| undo_batch(&writer, img, hash, SIZE, bid).unwrap();
        assert_eq!(undo(&img1, HASH_1, b1), UndoBatchOutcome::Restored);
        assert_eq!(undo(&img2, HASH_2, b1), UndoBatchOutcome::Restored);
        assert_eq!(undo(&img3, HASH_3, b1), UndoBatchOutcome::EditedAfterBatch);
        assert_eq!(undo(&img4, HASH_4, b1), UndoBatchOutcome::NotInBatch);

        let d1 = load_doc(&img1, HASH_1);
        assert_eq!(
            (
                d1.params.tone.shadows,
                d1.meta.last_batch_id,
                d1.history.head()
            ),
            (0, None, 0)
        );

        let d2 = load_doc(&img2, HASH_2);
        assert_eq!(
            (
                d2.params.tone.shadows,
                d2.meta.last_batch_id,
                d2.history.head()
            ),
            (10, None, 0)
        );

        assert_eq!(
            std::fs::read(sidecar_path(&img3)).unwrap(),
            img3_bytes_before_undo
        );
        let d3 = load_doc(&img3, HASH_3);
        assert_eq!(
            (d3.params.tone.shadows, d3.meta.last_batch_id.as_deref()),
            (60, Some(b2))
        );

        // Second undo of B1 on img1 -> NotInBatch; undo B2 on img3 reverts to B1.
        assert_eq!(undo(&img1, HASH_1, b1), UndoBatchOutcome::NotInBatch);
        assert_eq!(undo(&img3, HASH_3, b2), UndoBatchOutcome::Restored);
        let d3_after_b2 = load_doc(&img3, HASH_3);
        assert_eq!(
            (
                d3_after_b2.params.tone.shadows,
                d3_after_b2.meta.last_batch_id.as_deref()
            ),
            (35, Some(b1))
        );
    }

    // TC-UNIT-SIDE-026: unknown fields survive apply_batch_patch and undo_batch round-trips.
    #[test]
    fn batch_patch_preserves_unknown_fields_and_round_trips() {
        let dir = TmpDir::new("unknown");
        let writer = test_writer();
        let img = dir.0.join("IMG_0010.RAF");
        let src = source_info("IMG_0010.RAF", HASH_1);

        let initial = json!({
            "$schema": "https://literaw.app/schema/sidecar/3.json",
            "schema_version": 3,
            "process_version": 1,
            "app": { "name": "LiteRAW Studio", "version": "0.1.0" },
            "source": src,
            "meta": { "rating": 4, "future_meta": "keep_me" },
            "params": { "tone": { "shadows": 15, "future_knob": 7 } },
            "ext": { "plugin_x": { "v": 2 } },
            "ai_meta": { "m": "keep" }
        });
        std::fs::write(
            sidecar_path(&img),
            serde_json::to_vec_pretty(&initial).unwrap(),
        )
        .unwrap();

        let b1 = "01J9BATCH00000000000000010";
        apply_batch_patch(
            &writer,
            &img,
            &src,
            vec![PatchOp::Replace {
                path: "/params/tone/shadows".into(),
                value: json!(45),
                old: json!(15),
            }],
            b1,
        )
        .unwrap();

        let saved: Value =
            serde_json::from_slice(&std::fs::read(sidecar_path(&img)).unwrap()).unwrap();
        let mut for_schema = saved.clone();
        for_schema["params"]["tone"]
            .as_object_mut()
            .unwrap()
            .remove("future_knob");
        assert_schema_valid(&for_schema);
        assert_eq!(saved["meta"]["last_batch_id"], b1);
        assert_eq!(saved["meta"]["rating"], 4);
        assert_eq!(saved["meta"]["future_meta"], "keep_me");
        assert_eq!(saved["params"]["tone"]["shadows"], 45);
        assert_eq!(saved["params"]["tone"]["future_knob"], 7);
        assert_eq!(saved["ext"]["plugin_x"], json!({ "v": 2 }));
        assert_eq!(saved["ai_meta"], json!({ "m": "keep" }));

        assert_eq!(
            undo_batch(&writer, &img, HASH_1, SIZE, b1).unwrap(),
            UndoBatchOutcome::Restored
        );
        let restored: Value =
            serde_json::from_slice(&std::fs::read(sidecar_path(&img)).unwrap()).unwrap();
        assert_eq!(restored["params"]["tone"]["shadows"], 15);
        assert_eq!(restored["params"]["tone"]["future_knob"], 7);
        assert_eq!(restored["meta"]["future_meta"], "keep_me");
        assert!(restored["meta"].get("last_batch_id").is_none());
        assert_eq!(restored["ext"]["plugin_x"], json!({ "v": 2 }));
        assert_eq!(restored["ai_meta"], json!({ "m": "keep" }));
    }

    // TC-UNIT-SIDE-026: older loader without `last_batch_id` / `batch_id` fields ignores and
    // preserves them on round-trip (REQ-P13-04, REQ-P13-41).
    #[test]
    fn older_loader_ignores_and_preserves_last_batch_id() {
        #[derive(Debug, Serialize, Deserialize)]
        struct OldMeta {
            #[serde(skip_serializing_if = "Option::is_none")]
            rating: Option<u8>,
            #[serde(flatten)]
            extra: Map<String, Value>,
        }

        #[derive(Debug, Serialize, Deserialize)]
        struct OldHistoryEntry {
            i: u64,
            t: String,
            label_key: String,
            source: EntrySource,
            patch: Vec<PatchOp>,
            #[serde(flatten)]
            extra: Map<String, Value>,
        }

        let dir = TmpDir::new("old-loader");
        let writer = test_writer();
        let img = dir.0.join("IMG_0020.RAF");
        let src = source_info("IMG_0020.RAF", HASH_1);
        let b1 = "01J9BATCH00000000000000020";

        apply_batch_patch(
            &writer,
            &img,
            &src,
            vec![PatchOp::Add {
                path: "/params/tone/shadows".into(),
                value: json!(25),
            }],
            b1,
        )
        .unwrap();

        let mut on_disk: Value =
            serde_json::from_slice(&std::fs::read(sidecar_path(&img)).unwrap()).unwrap();
        assert_eq!(on_disk["schema_version"], SIDECAR_SCHEMA_VERSION);

        let mut old_meta: OldMeta = serde_json::from_value(on_disk["meta"].clone()).unwrap();
        old_meta.rating = Some(5);
        on_disk["meta"] = serde_json::to_value(&old_meta).unwrap();

        let old_entry: OldHistoryEntry =
            serde_json::from_value(on_disk["history"]["entries"][0].clone()).unwrap();
        on_disk["history"]["entries"][0] = serde_json::to_value(&old_entry).unwrap();

        // Both fields survived untouched through the older typed view.
        assert_eq!(on_disk["meta"]["last_batch_id"], b1);
        assert_eq!(on_disk["meta"]["rating"], 5);
        assert_eq!(on_disk["history"]["entries"][0]["batch_id"], b1);
    }

    // TC-UNIT-SIDE-026: manual edit after batch, newer schema, and invalid inputs.
    #[test]
    fn batch_patch_and_undo_edge_cases() {
        let dir = TmpDir::new("edges");
        let writer = test_writer();
        let img = dir.0.join("IMG_0030.RAF");
        let src = source_info("IMG_0030.RAF", HASH_1);
        let b1 = "01J9BATCH00000000000000030";

        // Reject empty batch_id or empty patch without creating a file.
        assert!(apply_batch_patch(&writer, &img, &src, vec![], b1).is_err());
        assert!(
            apply_batch_patch(
                &writer,
                &img,
                &src,
                vec![PatchOp::Add {
                    path: "/params/tone/shadows".into(),
                    value: json!(10),
                }],
                "",
            )
            .is_err()
        );
        assert!(!sidecar_path(&img).exists());

        // Apply B1, then append a manual UI edit (leaving meta.last_batch_id as B1).
        apply_batch_patch(
            &writer,
            &img,
            &src,
            vec![PatchOp::Add {
                path: "/params/tone/shadows".into(),
                value: json!(20),
            }],
            b1,
        )
        .unwrap();
        let mut loaded = load(&sidecar_path(&img), HASH_1, SIZE).unwrap().unwrap();
        loaded.doc.params.tone.shadows = 50;
        loaded.doc.history.record(
            &ParamChangeLite {
                changed_paths: vec!["/tone/shadows".into()],
                before: json!({ "tone": { "shadows": 20 } }),
                after: json!({ "tone": { "shadows": 50 } }),
                label: Some("edit.basic.shadows".into()),
                coalesce_key: None,
                source: "ui",
            },
            Instant::now(),
        );
        std::fs::write(
            sidecar_path(&img),
            serde_json::to_vec_pretty(&loaded.doc.to_value().unwrap()).unwrap(),
        )
        .unwrap();

        assert_eq!(
            undo_batch(&writer, &img, HASH_1, SIZE, b1).unwrap(),
            UndoBatchOutcome::EditedAfterBatch
        );

        // Newer schema is readonly: both apply and undo return SidecarError::Newer(99).
        let newer_img = dir.0.join("IMG_0099.RAF");
        let newer_src = source_info("IMG_0099.RAF", HASH_2);
        let newer_bytes = br#"{"schema_version":99}"#;
        std::fs::write(sidecar_path(&newer_img), newer_bytes).unwrap();
        assert!(matches!(
            apply_batch_patch(
                &writer,
                &newer_img,
                &newer_src,
                vec![PatchOp::Add {
                    path: "/params/tone/shadows".into(),
                    value: json!(5),
                }],
                b1,
            ),
            Err(SidecarError::Newer(99))
        ));
        assert!(matches!(
            undo_batch(&writer, &newer_img, HASH_2, SIZE, b1),
            Err(SidecarError::Newer(99))
        ));
        assert_eq!(
            std::fs::read(sidecar_path(&newer_img)).unwrap(),
            newer_bytes
        );
    }
}
