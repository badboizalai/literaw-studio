//! SPEC-L02 T-L02-05: `.xmp` import through the IPC commands.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

use literaw_app::ipc::error::{ErrorCode, ParamValue};
use literaw_app::ipc::events::MAX_EVENT_PAYLOAD;
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobId, JobKind, JobRegistry};
use literaw_app::preset::xmp_commands::{
    XmpBatchResults, preset_import_xmp, preset_import_xmp_batch, preset_import_xmp_batch_result,
};
use literaw_preset::xmp::{
    BatchImportResult, BatchItemStatus, DuplicatePolicy, PresetImportXmpResponse, XmpImportStatus,
};
use literaw_preset::{
    LibraryDirs, PresetLibrary, PresetListFilter, PresetSource, ProvenanceSource,
};
use tauri::Manager;

type App = tauri::App<tauri::test::MockRuntime>;

/// Records job events; optionally cancels the job on its first progress event.
#[derive(Default)]
struct Recorder {
    cancel_with: OnceLock<JobRegistry>,
    events: Mutex<Vec<JobEvent>>,
    terminal: Mutex<Option<mpsc::Sender<()>>>,
}

impl JobEventSink for Recorder {
    fn emit(&self, event: JobEvent) {
        if let (Some(jobs), JobEvent::Progress(progress)) = (self.cancel_with.get(), &event) {
            jobs.cancel(&progress.job_id).unwrap();
        }
        let terminal = matches!(
            event,
            JobEvent::Done(_) | JobEvent::Failed(_) | JobEvent::Cancelled(_)
        );
        self.events.lock().unwrap().push(event);
        if terminal && let Some(tx) = self.terminal.lock().unwrap().as_ref() {
            tx.send(()).unwrap();
        }
    }
}

struct Fixture {
    tmp: tempfile::TempDir,
    app: App,
    recorder: Arc<Recorder>,
    finished: mpsc::Receiver<()>,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let recorder = Arc::new(Recorder::default());
    let (tx, finished) = mpsc::channel();
    *recorder.terminal.lock().unwrap() = Some(tx);
    let library = PresetLibrary::open(LibraryDirs {
        system_dir: tmp.path().join("system"),
        user_dir: tmp.path().join("user"),
        packs_dir: tmp.path().join("packs"),
    });
    let app = tauri::test::mock_builder()
        .manage(Arc::new(library))
        .manage(JobRegistry::with_sink(Arc::clone(&recorder) as _))
        .manage(XmpBatchResults::default())
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    Fixture {
        tmp,
        app,
        recorder,
        finished,
    }
}

fn xmp(name: &str, group: &str, exposure: &str) -> String {
    format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description crs:Exposure2012="{exposure}"><crs:Name><rdf:Alt><rdf:li xml:lang="vi">{name}</rdf:li></rdf:Alt></crs:Name><crs:Group><rdf:Alt><rdf:li xml:lang="x-default">{group}</rdf:li></rdf:Alt></crs:Group></rdf:Description></rdf:RDF>"#
    )
}

fn write(dir: &Path, name: &str, body: &str) -> String {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    path.to_str().unwrap().to_owned()
}

async fn import(
    app: &App,
    path: &str,
    policy: Option<DuplicatePolicy>,
) -> Result<PresetImportXmpResponse, (ErrorCode, Option<String>)> {
    preset_import_xmp(app.state(), path.to_owned(), policy)
        .await
        .map_err(|error| {
            let reason = match error.params.and_then(|mut p| p.remove("reason")) {
                Some(ParamValue::Str(reason)) => Some(reason),
                _ => None,
            };
            (error.code, reason)
        })
}

async fn batch(
    f: &Fixture,
    paths: Vec<String>,
    policy: Option<DuplicatePolicy>,
) -> (JobId, BatchImportResult) {
    let id = preset_import_xmp_batch(f.app.state(), f.app.state(), f.app.state(), paths, policy)
        .await
        .unwrap();
    f.finished.recv_timeout(Duration::from_mins(1)).unwrap();
    let result = preset_import_xmp_batch_result(f.app.state(), id.clone())
        .await
        .unwrap();
    (id, result)
}

// TC-INT-XMP-001: one file, provenance, folder, name, duplicate policies and rejections.
#[tokio::test(flavor = "multi_thread")]
async fn single_file_import_and_duplicate_policies() {
    let f = fixture();
    let source = f.tmp.path().join("source");
    let path = write(
        &source,
        "warm.xmp",
        &xmp("Nắng ấm", " Cưới: &lt;2026&gt; / ../Phim. ", "+0.5"),
    );

    let first = import(&f.app, &path, None).await.unwrap();
    assert_eq!(first.status, XmpImportStatus::Imported);
    let id = first.preset_id.unwrap();
    assert!(id.starts_with("x_") && id.len() == 18, "{id}");

    let library = Arc::clone(f.app.state::<Arc<PresetLibrary>>().inner());
    let file = library.get(&id).unwrap().file;
    assert_eq!(file.provenance.source, ProvenanceSource::ImportXmp);
    assert_eq!(file.extra["xmp_file_name"], "warm.xmp");
    let summary = library.list(&PresetListFilter::default()).remove(0);
    assert_eq!(summary.source, PresetSource::User);
    assert_eq!(summary.folder.as_deref(), Some("Cưới 2026/Phim"));
    assert_eq!(summary.name_text.unwrap().vi, "Nắng ấm");
    let saved = f
        .tmp
        .path()
        .join("user/Cưới 2026/Phim")
        .join(format!("{id}.literaw-preset.json"));
    assert!(saved.is_file());

    for policy in [
        None,
        Some(DuplicatePolicy::Ask),
        Some(DuplicatePolicy::Skip),
    ] {
        let again = import(&f.app, &path, policy).await.unwrap();
        assert_eq!(again.status, XmpImportStatus::Duplicate);
        assert_eq!(again.preset_id, None);
        assert_eq!(again.existing_preset_id.as_deref(), Some(id.as_str()));
    }
    fs::write(&saved, "stale").unwrap();
    let replaced = import(&f.app, &path, Some(DuplicatePolicy::Replace))
        .await
        .unwrap();
    assert_eq!(replaced.preset_id.as_deref(), Some(id.as_str()));
    assert_eq!(library.get(&id).unwrap().file.id, id);
    for suffix in [2, 3] {
        let kept = import(&f.app, &path, Some(DuplicatePolicy::KeepBoth))
            .await
            .unwrap();
        assert_eq!(kept.preset_id, Some(format!("{id}_{suffix}")));
    }
    assert_eq!(library.list(&PresetListFilter::default()).len(), 3);

    let template = write(&source, "old.lrtemplate", "s = { id = \"x\" }");
    assert_eq!(
        import(&f.app, &template, None).await.unwrap_err(),
        (ErrorCode::PresetInvalid, Some("xmp_lrtemplate".to_owned()))
    );
    let text = write(&source, "notes.txt", "hi");
    assert_eq!(
        import(&f.app, &text, None).await.unwrap_err().0,
        ErrorCode::InvalidArg
    );
    let missing = source.join("gone.xmp");
    assert_eq!(
        import(&f.app, missing.to_str().unwrap(), None)
            .await
            .unwrap_err()
            .0,
        ErrorCode::NotFound
    );
}

// TC-INT-XMP-002: batch job kind, progress, bounded summary, per-file report and cancellation.
#[tokio::test(flavor = "multi_thread")]
async fn batch_import_job_reports_every_file_and_cancels() {
    assert_eq!(
        serde_json::to_value(JobKind::PresetImportXmp).unwrap(),
        "preset.import_xmp"
    );
    assert!(JobKind::ALL.contains(&JobKind::PresetImportXmp));

    let f = fixture();
    let folder = f.tmp.path().join("pack");
    for i in 0..4 {
        let exposure = format!("+0.{i}5");
        write(&folder, &format!("{i}.xmp"), &xmp("Tông", "Bộ", &exposure));
    }
    write(&folder.join("sub"), "deep.XMP", &xmp("Sâu", "Bộ", "+1.5"));
    write(&folder, "broken.xmp", "<rdf:RDF");
    write(&folder, "old.lrtemplate", "s = { id = \"x\" }");
    write(
        &folder,
        "sidecar.xmp",
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"/>"#,
    );
    write(&folder, "ignored.jpg", "jpg");

    let (id, result) = batch(&f, vec![folder.to_str().unwrap().to_owned()], None).await;
    let summary = &result.summary;
    assert_eq!((summary.ok, summary.duplicates, summary.failed), (5, 0, 3));
    assert!((summary.mean_coverage - 1.0).abs() < 1e-6);
    let item = |name: &str| result.items.iter().find(|i| i.file_name == name).unwrap();
    assert_eq!(item("deep.XMP").status, BatchItemStatus::Imported);
    assert!(item("0.xmp").report.is_some());
    for (name, key) in [
        ("broken.xmp", "common.xmp_import.error.malformed"),
        ("old.lrtemplate", "common.xmp_import.error.lrtemplate"),
        ("sidecar.xmp", "common.xmp_import.error.no_settings"),
    ] {
        assert_eq!(item(name).status, BatchItemStatus::Failed);
        assert_eq!(item(name).error_key.as_deref(), Some(key));
    }
    {
        let events = f.recorder.events.lock().unwrap();
        assert!(events.iter().any(|e| matches!(
            e,
            JobEvent::Progress(p) if p.job_id == id && p.kind == JobKind::PresetImportXmp && p.total == 8
        )));
        let done = events
            .iter()
            .find_map(|e| match e {
                JobEvent::Done(done) => Some(done),
                _ => None,
            })
            .unwrap();
        assert!(serde_json::to_vec(done).unwrap().len() <= MAX_EVENT_PAYLOAD);
        assert_eq!(done.summary["ok"], 5);
        assert_eq!(done.summary["failed"], 3);
        assert!(done.summary.get("items").is_none());
    }

    let (_, again) = batch(&f, vec![folder.to_str().unwrap().to_owned()], None).await;
    assert_eq!((again.summary.ok, again.summary.duplicates), (0, 5));

    // Cancel after the first file: what was imported stays, the rest is listed as cancelled.
    let f = fixture();
    let folder = f.tmp.path().join("cancel");
    let paths: Vec<String> = (0..3)
        .map(|i| {
            write(
                &folder,
                &format!("{i}.xmp"),
                &xmp("A", "", &format!("+{i}.1")),
            )
        })
        .collect();
    let jobs = f.app.state::<JobRegistry>().inner().clone();
    assert!(f.recorder.cancel_with.set(jobs).is_ok());
    let (id, result) = batch(&f, paths, None).await;
    assert_eq!((result.summary.ok, result.summary.failed), (1, 2));
    assert_eq!(
        result.items[2].error_key.as_deref(),
        Some("common.error.cancelled")
    );
    assert_eq!(
        f.app
            .state::<Arc<PresetLibrary>>()
            .list(&PresetListFilter::default())
            .len(),
        1
    );
    let events = f.recorder.events.lock().unwrap();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, JobEvent::Cancelled(c) if c.job_id == id))
    );
}

#[tokio::test]
async fn batch_rejects_empty_input_and_unknown_job() {
    let f = fixture();
    let empty =
        preset_import_xmp_batch(f.app.state(), f.app.state(), f.app.state(), vec![], None).await;
    assert_eq!(empty.unwrap_err().code, ErrorCode::InvalidArg);
    let unknown = preset_import_xmp_batch_result(f.app.state(), JobId("j_none".into())).await;
    assert_eq!(unknown.unwrap_err().code, ErrorCode::NotFound);
}
