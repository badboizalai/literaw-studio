//! SPEC-M02 T-M02-05: model download with a fake fetcher (no network).

#![allow(clippy::unwrap_used)]

use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use literaw_ai::{
    download::{ByteStream, DownloadProgress, FetchError, ModelDownloader, ModelFetcher},
    registry::{ModelRegistry, ModelState, Policy},
    runtime::{AiError, BuildProfile, Date},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const ID: &str = "test-model";
const NAME: &str = "m.fp32.onnx";
const SIZE: usize = 1_000_000;
const CHUNK: usize = 16 * 1024;

fn data() -> Vec<u8> {
    (0..=250u8).cycle().take(SIZE).collect()
}

#[derive(Clone)]
enum Step {
    /// Serves the content from `from` to the end.
    Serve,
    /// Serves until this absolute offset, then the connection drops.
    Cut(usize),
    Fail(FetchError),
    /// Same length, other bytes.
    Wrong,
    /// One byte more than the lock says.
    TooLong,
    /// Blocks inside `next_chunk`, like a stalled connection.
    Stall(Duration),
    /// The CDN object changed: `If-Range` fails, so the whole new object comes back.
    NewEtag,
}

/// Runs the scripted steps in order, then keeps serving.
#[derive(Default)]
struct Fake {
    script: Mutex<VecDeque<Step>>,
    /// `(url, from, if_range)` per request.
    requests: Mutex<Vec<(String, u64, Option<String>)>>,
    served: Arc<AtomicU64>,
    offline: bool,
    etag: Mutex<u32>,
}

struct Stream {
    bytes: Vec<u8>,
    end: Option<FetchError>,
    stall: Option<Duration>,
    etag: String,
    served: Arc<AtomicU64>,
}

impl ByteStream for Stream {
    fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, FetchError> {
        if let Some(d) = self.stall {
            thread::sleep(d);
        }
        if self.bytes.is_empty() {
            return self.end.map_or(Ok(None), Err);
        }
        let n = self.bytes.len().min(CHUNK);
        self.served.fetch_add(n as u64, Ordering::SeqCst);
        Ok(Some(self.bytes.drain(..n).collect()))
    }

    fn etag(&self) -> Option<&str> {
        Some(&self.etag)
    }

    fn total_len(&self) -> Option<u64> {
        None
    }
}

impl ModelFetcher for Fake {
    fn get_range(
        &self,
        url: &str,
        from: u64,
        if_range: Option<&str>,
    ) -> Result<Box<dyn ByteStream>, FetchError> {
        self.requests
            .lock()
            .unwrap()
            .push((url.into(), from, if_range.map(Into::into)));
        let step = self
            .script
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Step::Serve);
        let mut etag = self.etag.lock().unwrap();
        let mut start = usize::try_from(from).unwrap();
        let mut bytes = data();
        let (mut end, mut stall) = (None, None);
        match step {
            Step::Serve => {}
            Step::Cut(at) => {
                bytes.truncate(at);
                end = Some(FetchError::Io);
            }
            Step::Fail(error) => return Err(error),
            Step::Wrong => bytes.iter_mut().for_each(|b| *b ^= 1),
            Step::TooLong => bytes.push(0),
            Step::Stall(d) => stall = Some(d),
            Step::NewEtag => {
                *etag += 1;
                start = 0;
            }
        }
        Ok(Box::new(Stream {
            bytes: bytes.split_off(start.min(bytes.len())),
            end,
            stall,
            etag: format!("\"v{etag}\""),
            served: Arc::clone(&self.served),
        }))
    }

    fn is_offline(&self) -> bool {
        self.offline
    }
}

fn entry() -> Value {
    let license = json!({"id": "Apache-2.0", "evidence": [{"ref": "test", "grade": "primary"}]});
    let digits: Vec<String> = Sha256::digest(data())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    json!({
        "id": ID, "version": "1.0.0", "task": "other",
        "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-16"},
        "licenses": {"code": license, "weights": license, "dataset": license},
        "verdict": "GREEN", "commercial": "yes",
        "files": [{"name": NAME, "sha256": digits.concat(), "size": SIZE, "format": "onnx",
                   "precision": "fp32", "url_path": "v1/test-model/1.0.0/m.fp32.onnx"}],
        "notice_files": [], "ship": true, "dev_only": false,
    })
}

fn today() -> Result<Date, String> {
    "2026-12-23".parse()
}

#[allow(clippy::unnecessary_wraps)] // the `free_space` signature
fn plenty(_: &Path) -> io::Result<u64> {
    Ok(u64::MAX)
}

struct Fixture {
    dir: TempDir,
    registry: Arc<ModelRegistry>,
    fake: Arc<Fake>,
    downloader: ModelDownloader,
}

impl Fixture {
    fn with(script: Vec<Step>, entry: &Value, offline: bool) -> Self {
        let dir = TempDir::new().unwrap();
        let lock = json!({"schema_version": 2, "lock_seq": 1, "generated_by": "test",
                          "models": [entry]});
        let policy = Policy {
            profile: BuildProfile::Release,
            dev_models: false,
            app_version: "1.0.0".into(),
            bundled_lock: lock.to_string().into_bytes(),
            pubkeys: Vec::new(),
            today,
        };
        let registry = Arc::new(
            ModelRegistry::open(dir.path().join("bundled"), dir.path().join("store"), policy)
                .unwrap(),
        );
        let fake = Arc::new(Fake {
            script: Mutex::new(script.into()),
            offline,
            ..Fake::default()
        });
        let downloader = ModelDownloader::new(
            Arc::clone(&registry),
            fake.clone(),
            "https://models.literaw.example".into(),
            plenty,
        )
        .with_backoff([Duration::from_millis(1); 3]);
        Self {
            dir,
            registry,
            fake,
            downloader,
        }
    }

    fn new(script: Vec<Step>) -> Self {
        Self::with(script, &entry(), false)
    }

    fn run(&self) -> Result<(), AiError> {
        self.downloader
            .download(ID, &|_| {}, &CancellationToken::new())
    }

    fn file(&self, suffix: &str) -> PathBuf {
        self.dir
            .path()
            .join("store")
            .join(ID)
            .join("1.0.0")
            .join(format!("{NAME}{suffix}"))
    }

    fn froms(&self) -> Vec<u64> {
        let requests = self.fake.requests.lock().unwrap();
        requests.iter().map(|r| r.1).collect()
    }

    fn assert_installed(&self) {
        assert_eq!(fs::read(self.file("")).unwrap(), data());
        assert!(!self.file(".part").exists() && !self.file(".part.meta").exists());
        assert_eq!(self.registry.list()[0].state, ModelState::Ready);
    }

    fn assert_no_part(&self) {
        assert!(!self.file("").exists());
        assert!(!self.file(".part").exists() && !self.file(".part.meta").exists());
    }
}

fn reason(result: Result<(), AiError>) -> String {
    match result {
        Err(AiError::Download { reason }) => reason,
        other => panic!("expected a download error, got {other:?}"),
    }
}

// TC-UNIT-AIRT-006: cut at 40 % and 80 %, resumed with Range + If-Range.
#[test]
fn resumes_after_cuts() {
    let (a, b) = (SIZE * 2 / 5, SIZE * 4 / 5);
    let f = Fixture::new(vec![Step::Cut(a), Step::Cut(b)]);
    let seen = Mutex::new(Vec::<DownloadProgress>::new());
    f.downloader
        .download(
            ID,
            &|p| seen.lock().unwrap().push(p),
            &CancellationToken::new(),
        )
        .unwrap();
    f.assert_installed();
    assert_eq!(f.froms(), [0, a as u64, b as u64]);
    let requests = f.fake.requests.lock().unwrap();
    assert_eq!(
        requests[0].0,
        "https://models.literaw.example/v1/test-model/1.0.0/m.fp32.onnx"
    );
    assert_eq!(requests[1].2.as_deref(), Some("\"v0\""));
    assert!(f.fake.served.load(Ordering::SeqCst) <= SIZE as u64 * 105 / 100);
    let seen = seen.lock().unwrap();
    let last = seen.last().unwrap();
    assert_eq!((last.done, last.total), (SIZE as u64, SIZE as u64));
    assert!(seen.windows(2).all(|w| w[0].done <= w[1].done));
}

// TC-UNIT-AIRT-006
#[test]
fn changed_etag_restarts_from_zero() {
    let f = Fixture::new(vec![Step::Cut(SIZE / 2), Step::NewEtag]);
    f.run().unwrap();
    f.assert_installed();
    assert_eq!(f.froms(), [0, SIZE as u64 / 2, 0]);
}

// TC-UNIT-AIRT-006
#[test]
fn client_error_is_not_retried() {
    let f = Fixture::new(vec![Step::Fail(FetchError::Http(404))]);
    assert_eq!(reason(f.run()), "http_404");
    assert_eq!(f.froms().len(), 1);
    f.assert_no_part();
}

// TC-UNIT-AIRT-006: network, timeout and 5xx get three retries.
#[test]
fn transient_errors_are_retried_three_times() {
    for (error, want) in [
        (FetchError::Timeout, "timeout"),
        (FetchError::Io, "network"),
        (FetchError::Http(503), "http_503"),
    ] {
        let f = Fixture::new(vec![Step::Fail(error); 5]);
        assert_eq!(reason(f.run()), want);
        assert_eq!(f.froms().len(), 4);
    }
    let f = Fixture::new(vec![Step::Fail(FetchError::Timeout); 3]);
    f.run().unwrap();
    f.assert_installed();
}

// TC-UNIT-AIRT-006
#[test]
fn bad_content_is_downloaded_once_more() {
    for bad in [Step::Wrong, Step::TooLong] {
        let f = Fixture::new(vec![bad.clone()]);
        f.run().unwrap();
        f.assert_installed();
        assert_eq!(f.froms(), [0, 0]);

        let f = Fixture::new(vec![bad.clone(), bad, Step::Serve]);
        assert!(matches!(f.run(), Err(AiError::Integrity { .. })));
        assert_eq!(f.froms(), [0, 0]);
        f.assert_no_part();
    }
}

// TC-UNIT-AIRT-006
#[test]
fn full_disk_fails_before_any_request() {
    let f = Fixture::new(Vec::new());
    let need = SIZE as u64 * 11 / 10 + 100_000_000;
    for (free, ok) in [(need - 1, false), (need, true)] {
        let downloader = ModelDownloader::new(
            Arc::clone(&f.registry),
            f.fake.clone(),
            "https://models.literaw.example".into(),
            move |_: &Path| Ok(free),
        );
        let result = downloader.download(ID, &|_| {}, &CancellationToken::new());
        if ok {
            result.unwrap();
        } else {
            assert_eq!(reason(result), "disk");
            assert!(f.froms().is_empty());
        }
    }
}

// TC-UNIT-AIRT-006: cancel returns within 200 ms even on a stalled stream, and keeps `.part`.
#[test]
fn cancel_is_fast_and_keeps_the_part() {
    let f = Fixture::new(vec![
        Step::Cut(SIZE / 2),
        Step::Stall(Duration::from_secs(2)),
    ]);
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        trigger.cancel();
        Instant::now()
    });
    let result = f.downloader.download(ID, &|_| {}, &cancel);
    assert!(
        canceller.join().unwrap().elapsed()
            < Duration::from_millis(if cfg!(debug_assertions) { 1_000 } else { 200 })
    ); // stall is 2 s
    assert!(matches!(result, Err(AiError::Cancelled)));
    assert_eq!(
        fs::metadata(f.file(".part")).unwrap().len(),
        SIZE as u64 / 2
    );

    f.run().unwrap();
    f.assert_installed();
    assert_eq!(f.froms().last(), Some(&(SIZE as u64 / 2)));
}

// TC-UNIT-AIRT-006
#[test]
fn cancel_during_backoff() {
    let f = Fixture::new(vec![Step::Fail(FetchError::Io)]);
    let downloader = ModelDownloader::new(
        Arc::clone(&f.registry),
        f.fake.clone(),
        "https://models.literaw.example".into(),
        plenty,
    );
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        trigger.cancel();
    });
    let started = Instant::now();
    let result = downloader.download(ID, &|_| {}, &cancel);
    assert!(matches!(result, Err(AiError::Cancelled)));
    // 1 s backoff: the debug limit stays under it.
    assert!(
        started.elapsed() < Duration::from_millis(if cfg!(debug_assertions) { 900 } else { 250 })
    );
}

// TC-UNIT-AIRT-006: one download at a time; the second finds the file installed.
#[test]
fn concurrent_downloads_are_queued() {
    let f = Fixture::new(vec![Step::Stall(Duration::from_millis(2))]);
    thread::scope(|s| {
        let a = s.spawn(|| f.run());
        let b = s.spawn(|| f.run());
        a.join().unwrap().unwrap();
        b.join().unwrap().unwrap();
    });
    assert_eq!(f.froms(), [0]);
    f.assert_installed();
}

// TC-UNIT-AIRT-006: nothing is fetched when offline, gated or already installed.
#[test]
fn refuses_without_touching_the_network() {
    let offline = Fixture::with(Vec::new(), &entry(), true);
    assert!(matches!(offline.run(), Err(AiError::Offline)));

    let mut revoked = entry();
    revoked["revoked"] = json!(true);
    let gated = Fixture::with(Vec::new(), &revoked, false);
    assert!(matches!(gated.run(), Err(AiError::Gate(_))));

    let mut bundled_only = entry();
    bundled_only["files"][0]
        .as_object_mut()
        .unwrap()
        .remove("url_path");
    let no_url = Fixture::with(Vec::new(), &bundled_only, false);
    assert!(matches!(no_url.run(), Err(AiError::ModelRequired { .. })));

    let installed = Fixture::with(Vec::new(), &entry(), true);
    fs::create_dir_all(installed.file("").parent().unwrap()).unwrap();
    fs::write(installed.file(""), data()).unwrap();
    installed.run().unwrap();

    for f in [offline, gated, no_url, installed] {
        assert!(f.froms().is_empty());
    }
}
