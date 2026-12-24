//! `ai_*` logic against a mock CDN (SPEC-M02 T-M02-11): TC-INT-AIRT-003..006.

// Test code: a failed `expect` is a test failure.
#![allow(clippy::expect_used, clippy::format_collect, clippy::type_complexity)]

use literaw_ai::registry::Policy;
use literaw_ai::runtime::{BuildProfile, Date};
use literaw_app::ipc::ai::{AiConfig, AiEvent, AiEventSink, AiModelStateDto, AiState};
use literaw_app::ipc::error::{ErrorCode, ParamValue};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobRegistry};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use zip::write::SimpleFileOptions;

const ID: &str = "tiny";
const URL_PATH: &str = "v1/tiny/1.0.0/model.onnx";

#[derive(Debug)]
enum Seen {
    Job(JobEvent),
    Ai(AiEvent),
}

struct Sink(Mutex<Sender<Seen>>);

impl Sink {
    fn send(&self, seen: Seen) {
        let _ = self.0.lock().expect("sink").send(seen);
    }
}

impl JobEventSink for Sink {
    fn emit(&self, event: JobEvent) {
        self.send(Seen::Job(event));
    }
}

impl AiEventSink for Sink {
    fn emit(&self, event: AiEvent) {
        self.send(Seen::Ai(event));
    }
}

fn content() -> Vec<u8> {
    (0..=255).cycle().take(200_000).collect()
}

fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn lock() -> Vec<u8> {
    let license = serde_json::json!({
        "id": "Apache-2.0",
        "commercial_ok": "yes",
        "evidence": [{ "ref": "test", "grade": "primary" }]
    });
    let body = content();
    serde_json::to_vec(&serde_json::json!({
        "schema_version": 1,
        "generated_by": "test",
        "models": [{
            "id": ID,
            "version": "1.0.0",
            "task": "test",
            "source": { "url": "https://example.invalid", "retrieved_on": "2026-01-01" },
            "licenses": { "code": license, "weights": license, "dataset": license },
            "verdict": "GREEN",
            "commercial": "yes",
            "files": [{
                "name": "model.onnx",
                "sha256": sha_hex(&body),
                "size": body.len(),
                "format": "onnx",
                "precision": "fp32",
                "url_path": URL_PATH
            }],
            "notice_files": [],
            "attribution": "Test",
            "ship": true,
            "dev_only": false
        }]
    }))
    .expect("lock")
}

fn today() -> Result<Date, String> {
    "2026-12-23".parse()
}

struct Fixture {
    state: Arc<AiState>,
    jobs: JobRegistry,
    seen: Receiver<Seen>,
    dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture(base_url: String) -> Fixture {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "literaw-ai-ipc-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let (send, seen) = mpsc::channel();
    let sink = Arc::new(Sink(Mutex::new(send)));
    let config = AiConfig {
        data_dir: dir.clone(),
        bundled_dir: dir.join("bundled"),
        policy: Policy {
            profile: BuildProfile::Release,
            dev_models: false,
            app_version: "0.1.0".to_owned(),
            bundled_lock: lock(),
            pubkeys: Vec::new(),
            today,
        },
        base_url,
        backoff: [Duration::from_millis(1); 3],
    };
    Fixture {
        state: Arc::new(AiState::new(config, sink.clone()).expect("state")),
        jobs: JobRegistry::with_sink(sink),
        seen,
        dir,
    }
}

/// A runtime whose worker threads keep the mock server running while the test blocks.
fn cdn() -> (tokio::runtime::Runtime, MockServer) {
    let rt = tokio::runtime::Runtime::new().expect("runtime");
    let server = rt.block_on(MockServer::start());
    (rt, server)
}

fn answer(body: Vec<u8>) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("ETag", "\"v1\"")
        .set_body_bytes(body)
}

impl Fixture {
    /// Events up to the terminal job event, plus what follows it shortly.
    fn run_download(&self) -> Vec<Seen> {
        self.state.download(&self.jobs, ID).expect("job");
        let mut seen = Vec::new();
        while let Ok(event) = self.seen.recv_timeout(Duration::from_secs(20)) {
            let terminal = is_terminal(&event);
            seen.push(event);
            if terminal {
                break;
            }
        }
        while let Ok(event) = self.seen.recv_timeout(Duration::from_millis(200)) {
            seen.push(event);
        }
        seen
    }

    fn model_file(&self) -> PathBuf {
        self.dir.join("models/tiny/1.0.0/model.onnx")
    }

    fn state_of_model(&self) -> AiModelStateDto {
        self.state.models()[0].state
    }
}

fn is_terminal(seen: &Seen) -> bool {
    matches!(
        seen,
        Seen::Job(JobEvent::Done(_) | JobEvent::Failed(_) | JobEvent::Cancelled(_))
    )
}

fn failure(seen: &[Seen]) -> (ErrorCode, Option<ParamValue>) {
    let error = seen.iter().find_map(|s| match s {
        Seen::Job(JobEvent::Failed(e)) => Some(&e.error),
        _ => None,
    });
    let error = error.expect("job failed");
    let reason = error.params.as_ref().and_then(|p| p.get("reason").cloned());
    (error.code, reason)
}

// TC-INT-AIRT-003: ensure -> required -> download -> ready, one terminal event.
#[test]
fn ensure_download_ready() {
    let (rt, server) = cdn();
    rt.block_on(
        Mock::given(method("GET"))
            .and(path(format!("/{URL_PATH}")))
            .respond_with(answer(content()))
            .mount(&server),
    );
    let f = fixture(server.uri());

    let ensured = f.state.ensure(ID).expect("ensure");
    assert_eq!(ensured.state, AiModelStateDto::Absent);
    let Ok(Seen::Ai(AiEvent::Required(required))) = f.seen.try_recv() else {
        panic!("no model-required event");
    };
    assert_eq!(required.model_id, ID);
    assert_eq!(required.size_bytes, 200_000);
    assert_eq!(required.license.weights.as_deref(), Some("Apache-2.0"));
    assert!(!required.offline);
    // Asking never downloads.
    let requests = rt.block_on(server.received_requests()).expect("requests");
    assert!(requests.is_empty());

    let seen = f.run_download();
    assert_eq!(seen.iter().filter(|s| is_terminal(s)).count(), 1);
    let done = seen
        .iter()
        .position(|s| matches!(s, Seen::Job(JobEvent::Done(_))))
        .expect("done");
    let ready = seen
        .iter()
        .position(|s| matches!(s, Seen::Ai(AiEvent::Ready(_))))
        .expect("ready");
    assert!(done < ready);
    assert!(seen.iter().any(|s| matches!(
        s,
        Seen::Job(JobEvent::Progress(p)) if p.current.as_deref() == Some(ID) && p.total == 200_000
    )));
    assert_eq!(std::fs::read(f.model_file()).expect("file"), content());
    assert_eq!(f.state_of_model(), AiModelStateDto::Ready);
    assert_eq!(
        f.state.ensure(ID).expect("ensure").state,
        AiModelStateDto::Ready
    );

    assert_eq!(f.state.delete(ID).expect("delete").freed_bytes, 200_000);
    assert_eq!(f.state_of_model(), AiModelStateDto::Absent);
    assert_eq!(
        f.state.delete("../x").expect_err("unknown id").code,
        ErrorCode::NotFound
    );
}

// TC-INT-AIRT-004: a dropped transfer resumes with Range + If-Range.
#[test]
fn dropped_transfer_resumes() {
    let (rt, server) = cdn();
    let body = content();
    rt.block_on(async {
        Mock::given(method("GET"))
            .and(header("range", "bytes=80000-"))
            .and(header("if-range", "\"v1\""))
            .respond_with(
                ResponseTemplate::new(206)
                    .insert_header("ETag", "\"v1\"")
                    .insert_header("Content-Range", "bytes 80000-199999/200000")
                    .set_body_bytes(body[80_000..].to_vec()),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(answer(body[..80_000].to_vec()))
            .expect(1)
            .mount(&server)
            .await;
    });
    let f = fixture(server.uri());

    let seen = f.run_download();
    assert!(
        seen.iter()
            .any(|s| matches!(s, Seen::Job(JobEvent::Done(_))))
    );
    assert_eq!(std::fs::read(f.model_file()).expect("file"), body);
    rt.block_on(server.verify());
}

// TC-INT-AIRT-005: wrong content is fetched twice, then refused, and leaves nothing behind.
#[test]
fn wrong_content_is_refused() {
    let (rt, server) = cdn();
    rt.block_on(
        Mock::given(method("GET"))
            .respond_with(answer(vec![7; 200_000]))
            .expect(2)
            .mount(&server),
    );
    let f = fixture(server.uri());

    let seen = f.run_download();
    assert_eq!(failure(&seen).0, ErrorCode::ModelIntegrity);
    let left = std::fs::read_dir(f.model_file().parent().expect("dir")).expect("dir");
    assert_eq!(left.count(), 0);
    rt.block_on(server.verify());
}

// TC-INT-AIRT-005: an HTTP error reports its status; redirects are not followed.
#[test]
fn http_errors_and_redirects_fail() {
    for (status, reason) in [(404, "http_404"), (302, "http_302")] {
        let (rt, server) = cdn();
        rt.block_on(
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(status)
                        .insert_header("Location", "https://elsewhere.invalid/x"),
                )
                .expect(1)
                .mount(&server),
        );
        let f = fixture(server.uri());

        let seen = f.run_download();
        assert_eq!(
            failure(&seen),
            (ErrorCode::ModelDownload, Some(ParamValue::from(reason)))
        );
        rt.block_on(server.verify());
    }
}

// TC-INT-AIRT-006: Air-gapped opens no connection.
#[test]
fn air_gapped_makes_no_request() {
    let (rt, server) = cdn();
    let f = fixture(server.uri());
    f.state.set_air_gapped(true);

    let error = f.state.download(&f.jobs, ID).expect_err("offline");
    assert_eq!(error.code, ErrorCode::NetworkOff);
    f.state.ensure(ID).expect("ensure");
    assert!(matches!(
        f.seen.try_recv(),
        Ok(Seen::Ai(AiEvent::Required(r))) if r.offline
    ));
    let requests = rt.block_on(server.received_requests()).expect("requests");
    assert!(requests.is_empty());
}

fn pack(file: &Path, entries: &[(&str, &[u8])], sha256: &str) {
    let manifest = serde_json::json!({
        "format": 1,
        "models": [{
            "id": ID,
            "version": "1.0.0",
            "files": [{ "name": "model.onnx", "sha256": sha256 }]
        }]
    });
    let mut zip = zip::ZipWriter::new(std::fs::File::create(file).expect("pack"));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("manifest.json", stored).expect("entry");
    zip.write_all(manifest.to_string().as_bytes())
        .expect("write");
    for (name, bytes) in entries {
        zip.start_file(*name, stored).expect("entry");
        zip.write_all(bytes).expect("write");
    }
    zip.finish().expect("finish");
}

// TC-INT-AIRT-006: offline import takes only what the lock lists.
#[test]
fn offline_import() {
    let f = fixture("https://models.literaw.example".to_owned());
    f.state.set_air_gapped(true);
    let file = f.dir.join("pack.lrmodels");
    let body = content();
    let good = sha_hex(&body);
    let entry = "tiny/1.0.0/model.onnx";
    let tampered = vec![1; body.len()];
    let longer = [body.clone(), vec![0]].concat();

    let refused: [(&[(&str, &[u8])], &str); 6] = [
        // Zip-slip, next to and instead of the listed file.
        (&[(entry, &body), ("../evil.onnx", &body)], &good),
        (&[("../../model.onnx", &body)], &good),
        // A file the manifest does not list, or a hash the lock does not have.
        (&[(entry, &body), ("tiny/1.0.0/extra.bin", &body)], &good),
        (&[(entry, &body)], "00"),
        // Content that is not what the lock says.
        (&[(entry, &tampered)], &good),
        (&[(entry, &longer)], &good),
    ];
    for (entries, sha256) in refused {
        pack(&file, entries, sha256);
        let error = f.state.import_offline(&file).expect_err("refused");
        assert_eq!(error.code, ErrorCode::ModelIntegrity);
        assert!(!f.model_file().exists());
        assert!(!f.dir.join("evil.onnx").exists());
    }
    let left = std::fs::read_dir(f.dir.join("models")).map_or(0, Iterator::count);
    assert_eq!(left, 0, "no unpack folder stays behind");

    pack(&file, &[(entry, &body)], &good);
    let imported = f.state.import_offline(&file).expect("import");
    assert_eq!(imported.model_ids, [ID]);
    assert_eq!(f.state_of_model(), AiModelStateDto::Ready);
    assert!(matches!(f.seen.try_recv(), Ok(Seen::Ai(AiEvent::Ready(_)))));

    let other = f.dir.join("pack.zip");
    std::fs::copy(&file, &other).expect("copy");
    assert_eq!(
        f.state.import_offline(&other).expect_err("name").code,
        ErrorCode::InvalidArg
    );
}

#[test]
fn health_and_cache_reset() {
    let f = fixture("https://models.literaw.example".to_owned());
    let health = f.dir.join("models/ai-health.json");
    std::fs::create_dir_all(f.dir.join("models")).expect("dir");
    std::fs::write(
        &health,
        r#"{"version":1,"entries":[{"status":"bad"},{"status":"ok"}]}"#,
    )
    .expect("write");
    assert_eq!(f.state.runtime().health.bad_configs, 1);
    f.state.reset_health().expect("reset");
    f.state.reset_health().expect("reset twice");
    assert_eq!(f.state.runtime().health.bad_configs, 0);
    assert_eq!(f.state.purge_cache().expect("purge").freed_bytes, 0);
}

#[test]
fn only_https_or_loopback_origins() {
    use literaw_app::net::models::HttpModelFetcher;
    assert!(HttpModelFetcher::new("https://models.literaw.example").is_ok());
    assert!(HttpModelFetcher::new("http://models.literaw.example").is_err());
    assert!(HttpModelFetcher::new("file:///etc/passwd").is_err());
}
