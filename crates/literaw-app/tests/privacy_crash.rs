//! SPEC-D06 T-D06-12: sending crash reports, preview, sent list and local deletion.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::{ErrorKind, Read};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use literaw_app::ipc::error::ErrorCode;
use literaw_app::net::crash::{CrashSender, FailReason};
use literaw_app::privacy::PrivacyState;
use literaw_app::privacy::consent::{ConsentSource, ConsentStore};
use literaw_app::privacy::crash::{self, CrashSend};
use literaw_core::settings::SettingsStore;
use literaw_io::library::LibraryIndex;
use literaw_telemetry::crash::CrashLedger;
use serde_json::{Value, json};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const PANIC: &str = "20261226T093742Z-abc123";
const NATIVE: &str = "20261226T093743Z-abc124";

struct Fixture {
    dir: tempfile::TempDir,
    settings: Arc<SettingsStore>,
    privacy: PrivacyState,
    ledger: CrashLedger,
    index: LibraryIndex,
}

impl Fixture {
    /// Crash reporting is granted when `granted`; the destination is `origin`.
    fn new(origin: &str, granted: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("crash")).unwrap();
        let settings = Arc::new(SettingsStore::load(dir.path().join("settings.json")));
        let privacy = PrivacyState::open(Arc::clone(&settings), Some(&dsn(origin)));
        let fixture = Self {
            ledger: CrashLedger::new(dir.path().join("crash")),
            index: LibraryIndex::open(dir.path().join("index.db")).unwrap(),
            dir,
            settings,
            privacy,
        };
        if granted {
            fixture.consent(true);
        }
        fixture
    }

    fn consent(&self, crash: bool) {
        let log = self.dir.path().join("consent-log.jsonl");
        ConsentStore::open(Arc::clone(&self.settings), log, true)
            .set(crash, false, ConsentSource::Settings)
            .unwrap();
    }

    fn crash_dir(&self) -> PathBuf {
        self.dir.path().join("crash")
    }

    fn panic_report(&self, message: &str) {
        let report = report(
            PANIC,
            "panic",
            &json!({"message": message, "backtrace": ["<h:0123abcd>:9"]}),
        );
        fs::write(self.crash_dir().join(format!("{PANIC}-panic.json")), report).unwrap();
    }

    fn native_report(&self, dump: &[u8]) {
        let report = report(NATIVE, "native", &json!({"exception_code": "0xC0000005"}));
        fs::write(self.crash_dir().join(format!("{NATIVE}.dmp.json")), report).unwrap();
        fs::write(self.crash_dir().join(format!("{NATIVE}.dmp")), dump).unwrap();
    }

    fn send(&self, id: &str, minidump: bool) -> Result<CrashSend, ErrorCode> {
        crash::send(&self.privacy, &self.ledger, &self.index, id, minidump).map_err(|e| e.code)
    }

    fn pending(&self) -> usize {
        self.ledger.pending().unwrap().len()
    }

    fn files(&self) -> Vec<String> {
        names(&self.crash_dir())
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn dsn(origin: &str) -> String {
    format!("{}/42", origin.replacen("://", "://public-key@", 1))
}

fn report(id: &str, kind: &str, details: &Value) -> String {
    let mut report = json!({
        "schema_version": 1, "id": id, "at": "2026-12-26T09:37:42Z", "kind": kind,
        "app": {"version": "0.1.0", "build": "dev", "api_version": "1.0"},
        "system": {"gpu_driver": "32.0.15.6636"},
        "recent_log": ["opened <h:deadbeef>"]
    });
    report[kind] = details.clone();
    report.to_string()
}

fn gunzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut out).unwrap();
    out
}

fn incompressible(len: usize) -> Vec<u8> {
    let mut bytes = vec![0; len];
    blake3::Hasher::new().finalize_xof().fill(&mut bytes);
    bytes[..4].copy_from_slice(b"MDMP");
    bytes
}

/// A mock Sentry; the fixture code is blocking, so the server gets its own runtime.
struct Sentry {
    rt: tokio::runtime::Runtime,
    server: MockServer,
}

impl Sentry {
    fn new(response: ResponseTemplate) -> Self {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let server = rt.block_on(async {
            let server = MockServer::start().await;
            Mock::given(any())
                .respond_with(response)
                .mount(&server)
                .await;
            server
        });
        Self { rt, server }
    }

    fn requests(&self) -> Vec<Request> {
        self.rt.block_on(self.server.received_requests()).unwrap()
    }
}

fn failed(reason: FailReason) -> Result<CrashSend, ErrorCode> {
    Ok(CrashSend::Failed { reason })
}

// TC-INT-TEL-003
#[test]
fn air_gapped_or_missing_consent_sends_nothing() {
    let sentry = Sentry::new(ResponseTemplate::new(200));
    let f = Fixture::new(&sentry.server.uri(), false);
    f.panic_report("boom");
    assert_eq!(f.send(PANIC, false), Err(ErrorCode::ConsentRequired));

    f.consent(true);
    f.settings
        .apply_patch(&json!({"privacy": {"air_gapped": true}}))
        .unwrap();
    assert_eq!(f.send(PANIC, false), Err(ErrorCode::NetworkOff));
    // The preview stays available, and the saved choice is untouched.
    assert!(crash::preview(&f.ledger, &f.index, PANIC).is_ok());
    assert!(f.settings.get().privacy.crash_reports);

    let no_dsn = PrivacyState::open(Arc::clone(&f.settings), None);
    f.settings
        .apply_patch(&json!({"privacy": {"air_gapped": false}}))
        .unwrap();
    let err = crash::send(&no_dsn, &f.ledger, &f.index, PANIC, false).unwrap_err();
    assert_eq!(err.code, ErrorCode::ConsentRequired);

    assert!(sentry.requests().is_empty());
    assert_eq!(f.pending(), 1);
}

// TC-INT-TEL-004, TC-INT-TEL-006
#[test]
fn a_sent_report_matches_its_preview_and_is_listed() {
    let sentry = Sentry::new(ResponseTemplate::new(200));
    let f = Fixture::new(&sentry.server.uri(), true);
    f.panic_report("Cannot open <h:3f1a9c02>");
    let preview = crash::preview(&f.ledger, &f.index, PANIC).unwrap();
    assert!(!preview.has_minidump);
    assert_eq!(preview.bytes as usize, preview.json.len());
    assert!(
        sentry.requests().is_empty(),
        "nothing goes without a click on send"
    );

    let sent = serde_json::to_value(f.send(PANIC, true).unwrap()).unwrap();
    let requests = sentry.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(request.url.path(), "/api/42/envelope/");
    let header = |name: &str| request.headers[name].to_str().unwrap().to_owned();
    assert!(header("x-sentry-auth").contains("sentry_key=public-key"));
    assert_eq!(header("content-encoding"), "gzip");
    assert!(!request.headers.contains_key("authorization"));

    // A panic has no dump, so the ticked box adds nothing: the body is the preview.
    let body = gunzip(&request.body);
    assert_eq!(
        blake3::hash(&body),
        blake3::hash(preview.json.as_bytes()),
        "preview and wire bytes differ"
    );
    for forbidden in [
        "\"user\"",
        "server_name",
        "sent_at",
        "attachment",
        "3f1a9c02",
    ] {
        assert!(!preview.json.contains(forbidden), "{forbidden}");
    }

    assert_eq!(f.pending(), 0);
    let outbox = serde_json::to_value(crash::outbox(&f.ledger).unwrap()).unwrap();
    assert_eq!(outbox["sent"].as_array().unwrap().len(), 1);
    let entry = &outbox["sent"][0];
    assert_eq!(
        sent,
        json!({"status": "sent", "eventId": entry["eventId"].clone()})
    );
    assert_eq!(entry["bytes"], request.body.len());
    assert_eq!(entry["minidump"], false);
    let session = outbox["session"].as_str().unwrap();
    assert!(session.contains("\"sessions\""));
    assert!(!session.contains("\"did\"") && !session.contains("\"sid\""));

    // A report that was already handled cannot be sent again.
    assert_eq!(f.send(PANIC, false), Err(ErrorCode::NotFound));
    assert_eq!(f.send("../settings", false), Err(ErrorCode::NotFound));
    assert_eq!(sentry.requests().len(), 1);
}

// TC-INT-TEL-004
#[test]
fn a_ticked_minidump_is_sent_as_a_scrubbed_copy() {
    let sentry = Sentry::new(ResponseTemplate::new(200));
    let f = Fixture::new(&sentry.server.uri(), true);
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap();
    let utf16: Vec<u8> = home.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let dump = [b"MDMP\0\0", home.as_bytes(), &utf16].concat();
    f.native_report(&dump);
    assert!(
        crash::preview(&f.ledger, &f.index, NATIVE)
            .unwrap()
            .has_minidump
    );

    assert!(matches!(f.send(NATIVE, true), Ok(CrashSend::Sent { .. })));
    let body = gunzip(&sentry.requests()[0].body);
    let contains = |needle: &[u8]| body.windows(needle.len()).any(|w| w == needle);
    assert!(contains(b"event.minidump") && contains(b"MDMP"));
    assert!(!contains(home.as_bytes()) && !contains(&utf16));
    assert_eq!(
        fs::read(f.crash_dir().join(format!("{NATIVE}.dmp"))).unwrap(),
        dump
    );
    assert!(crash::outbox(&f.ledger).unwrap().sent[0].minidump);
}

// TC-INT-TEL-004: a library file name in the report blocks it before any connection.
#[test]
fn pii_and_oversize_are_refused_without_a_request() {
    let sentry = Sentry::new(ResponseTemplate::new(200));
    let f = Fixture::new(&sentry.server.uri(), true);
    f.index
        .write(|c| {
            c.execute_batch(
                "INSERT INTO folders (id, path) VALUES ('f', '/p');
                 INSERT INTO images (id, folder_id, filename, filename_nfc, ext, kind, src_size, src_mtime)
                 VALUES ('i', 'f', 'PortraitSession.ARW', 'PortraitSession.ARW', 'arw', 'raw', 1, 1);",
            )
        })
        .unwrap();
    f.panic_report("could not read portraitsession");
    assert_eq!(f.send(PANIC, false), failed(FailReason::PiiBlocked));
    let err = crash::preview(&f.ledger, &f.index, PANIC).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    let err = serde_json::to_value(err).unwrap();
    assert_eq!(err["params"]["reason"], "pii_blocked");
    assert!(!err.to_string().to_lowercase().contains("portraitsession"));

    f.native_report(&incompressible(5 * 1024 * 1024));
    assert_eq!(f.send(NATIVE, true), failed(FailReason::TooLarge));

    assert!(sentry.requests().is_empty());
    assert_eq!(f.pending(), 2);
    assert!(crash::outbox(&f.ledger).unwrap().sent.is_empty());
}

// TC-INT-TEL-004: only network errors, 429 and 5xx are retried; redirects are not followed.
#[test]
fn failures_keep_the_report_and_retry_at_most_three_times() {
    let elsewhere = Sentry::new(ResponseTemplate::new(200));
    let redirect =
        ResponseTemplate::new(307).insert_header("location", elsewhere.server.uri().as_str());
    for (response, attempts) in [
        (ResponseTemplate::new(503), 3),
        (ResponseTemplate::new(400), 1),
        (redirect, 1),
    ] {
        let sentry = Sentry::new(response);
        let f = Fixture::new(&sentry.server.uri(), true);
        f.panic_report("boom");
        assert_eq!(f.send(PANIC, false), failed(FailReason::Network));
        assert_eq!(sentry.requests().len(), attempts);
        assert_eq!(f.pending(), 1);
    }
    assert!(elsewhere.requests().is_empty());
}

// TC-INT-TEL-002: nothing is retried once consent is withdrawn.
#[test]
fn withdrawing_consent_between_attempts_stops_the_retries() {
    let sentry = Sentry::new(ResponseTemplate::new(503));
    let f = Fixture::new(&sentry.server.uri(), true);
    f.panic_report("boom");
    thread::scope(|s| {
        let sending = s.spawn(|| f.send(PANIC, false));
        while sentry.requests().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        f.consent(false);
        let revoked = Instant::now();
        assert_eq!(sending.join().unwrap(), Err(ErrorCode::ConsentRequired));
        assert!(revoked.elapsed() < Duration::from_secs(1));
    });
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(sentry.requests().len(), 1);
    assert_eq!(f.pending(), 1);
}

// TC-INT-TEL-002: a peer that reads slowly, or not at all, is cut off within a second.
#[test]
fn withdrawing_consent_cuts_a_request_in_flight() {
    // Larger than what the socket buffers of both ends can swallow.
    const BODY: usize = 64 * 1024 * 1024;
    for stalled in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let sender = CrashSender::new(&dsn(&format!("http://{}", listener.local_addr().unwrap())));
        let sender = sender.unwrap();
        let allowed = Arc::new(AtomicBool::new(true));
        let flag = Arc::clone(&allowed);
        let sending = thread::spawn(move || {
            sender.send(
                vec![7; BODY],
                &(Arc::new(move || flag.load(Ordering::SeqCst)) as _),
            )
        });

        let (mut peer, _) = listener.accept().unwrap();
        let mut chunk = vec![0; 16 * 1024];
        let mut received = peer.read(&mut chunk).unwrap();
        assert!(received > 0);
        for _ in 0..10 {
            thread::sleep(Duration::from_millis(30));
            if !stalled {
                received += peer.read(&mut chunk).unwrap();
            }
        }
        allowed.store(false, Ordering::SeqCst);
        let revoked = Instant::now();
        assert_eq!(sending.join().unwrap(), Err(FailReason::Network));
        assert!(revoked.elapsed() < Duration::from_secs(1));

        // Only what was already in the socket buffers arrives, then the connection ends.
        peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        loop {
            match peer.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => received += n,
                Err(e) => {
                    assert_eq!(e.kind(), ErrorKind::ConnectionReset);
                    break;
                }
            }
        }
        assert!(received < BODY, "the whole body arrived");
        listener.set_nonblocking(true).unwrap();
        assert!(listener.accept().is_err(), "a new request was started");
    }
}

// TC-INT-TEL-007
#[test]
fn deleting_my_data_keeps_the_ledger_the_sent_list_and_the_choice() {
    let sentry = Sentry::new(ResponseTemplate::new(200));
    let f = Fixture::new(&sentry.server.uri(), true);
    f.panic_report("boom");
    let Ok(CrashSend::Sent { event_id }) = f.send(PANIC, false) else {
        panic!("not sent");
    };
    f.native_report(b"MDMP");
    // A report whose writer died before the rename.
    fs::write(f.crash_dir().join(format!("{NATIVE}.dmp.json.tmp")), "{").unwrap();
    let ledger = fs::read(f.crash_dir().join("ledger.json")).unwrap();

    let deleted = crash::delete_my_data(&f.ledger).unwrap();
    assert_eq!(
        serde_json::to_value(deleted).unwrap(),
        json!({"eventIds": [event_id]})
    );
    assert_eq!(f.files(), ["crash-sent.jsonl", "ledger.json"]);
    assert_eq!(fs::read(f.crash_dir().join("ledger.json")).unwrap(), ledger);
    assert!(f.privacy.crash_allowed());
    assert_eq!(sentry.requests().len(), 1);
}

// TC-INT-TEL-006: the sent list forgets entries after 90 days, on disk too.
#[test]
fn sent_entries_expire_after_90_days() {
    let f = Fixture::new("http://127.0.0.1:9", false);
    let path = f.crash_dir().join("crash-sent.jsonl");
    let line = |id: &str, at: &str| {
        json!({"report_id": PANIC, "event_id": id, "at": at, "bytes": 1, "minidump": false})
            .to_string()
    };
    let recent = line("new", &literaw_io::sidecar::now_rfc3339_utc());
    fs::write(
        &path,
        format!("{}\n{recent}\n", line("old", "2026-01-01T00:00:00Z")),
    )
    .unwrap();
    let sent = crash::outbox(&f.ledger).unwrap().sent;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].event_id, "new");
    assert_eq!(fs::read_to_string(path).unwrap().lines().count(), 1);
}
