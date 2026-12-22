//! T-P13-08 — open → load → `EditSession` → autosave → close (REQ-P13-06, -12).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead as _, BufReader, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::close::close_session;
use literaw_app::session::events::{DevSidecarState, SidecarReason, SidecarSaveState};
use literaw_app::session::open::{OpenRequest, Opened, open_session};
use literaw_core::graph::Roi;
use literaw_core::params::{ResetScope, SourceKind};
use literaw_io::sidecar::{SidecarError, SidecarWriter, SourceInfo, sidecar_path};
use serde_json::{Value, json};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("literaw-p13-08-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open(
    sessions: &SessionRegistry,
    writer: &Arc<SidecarWriter>,
    image: &Path,
    states: &Arc<Mutex<Vec<DevSidecarState>>>,
) -> Opened {
    let sink = states.clone();
    let request = OpenRequest {
        session_id: "s1".into(),
        image_id: "img1".into(),
        image,
        source: SourceInfo {
            filename: "IMG_0001.RAF".into(),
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
                w: 64,
                h: 64,
            },
            1,
        ),
        stamp: "20261222T000000",
    };
    open_session(
        sessions,
        writer,
        request,
        |_| {},
        move |e| sink.lock().unwrap().push(e),
        |_| {},
    )
    .unwrap()
}

fn set(sessions: &SessionRegistry, patch: &Value) {
    let session = sessions.get("s1").unwrap();
    session.set_params(patch, None, None).unwrap();
}

fn on_disk(image: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(sidecar_path(image)).unwrap()).unwrap()
}

// REQ-P13-12: close flushes before the debounce is due, and reopening loads the edit.
#[test]
fn close_flushes_and_reopen_loads() {
    let dir = TempDir::new("close");
    let image = dir.0.join("IMG_0001.RAF");
    let (sessions, writer) = (SessionRegistry::default(), Arc::new(SidecarWriter::start()));
    let states = Arc::default();

    assert!(!open(&sessions, &writer, &image, &states).readonly);
    close_session(&sessions, &writer, "s1").unwrap();
    assert!(!sidecar_path(&image).exists(), "opening must not write");

    open(&sessions, &writer, &image, &states);
    set(&sessions, &json!({"tone": {"shadows": 25}}));
    set(&sessions, &json!({"vibrance": 7}));
    set(&sessions, &json!({"vibrance": null}));
    close_session(&sessions, &writer, "s1").unwrap();
    assert!(sessions.get("s1").is_err());

    let doc = on_disk(&image);
    assert_eq!(doc["params"], json!({"tone": {"shadows": 25}}));
    assert!(doc["history"]["entries"].as_array().is_some());

    open(&sessions, &writer, &image, &states);
    let params = sessions.get("s1").unwrap().params().params.0;
    assert_eq!(params, json!({"tone": {"shadows": 25}}));
}

#[test]
fn failed_flush_on_close_returns_e_sidecar_write() {
    let dir = TempDir::new("fail");
    let image = dir.0.join("IMG_0001.RAF");
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::with_write_fn(
        Arc::new(|| Duration::ZERO),
        Arc::new(|_: &Path, _: &[u8], _| Err(SidecarError::Write(ErrorKind::StorageFull))),
    ));
    open(&sessions, &writer, &image, &Arc::default());
    set(&sessions, &json!({"vibrance": 3}));

    let err = close_session(&sessions, &writer, "s1").unwrap_err();
    assert_eq!(err.code, ErrorCode::SidecarWrite);
    assert!(sessions.get("s1").is_err());
}

// TC-UNIT-SIDE-003: a newer sidecar opens read-only; mutations give E_SIDECAR_NEWER and the file
// is not written (AC-P13-04).
#[test]
fn newer_sidecar_is_read_only() {
    for (name, field) in [("schema", "schema_version"), ("process", "process_version")] {
        let dir = TempDir::new(name);
        let image = dir.0.join("IMG_0001.RAF");
        let mut doc = json!({
            "schema_version": 3,
            "app": {"name": "LiteRAW Studio", "version": "9.0.0"},
            "source": {"filename": "IMG_0001.RAF", "size": 4, "fast_hash": "blake3:abcd", "kind": "raw"},
            "params": {"tone": {"shadows": 40, "from_the_future": 1}, "new_section": {"x": 1}},
        });
        doc[field] = json!(99);
        std::fs::write(sidecar_path(&image), serde_json::to_vec(&doc).unwrap()).unwrap();
        let bytes = std::fs::read(sidecar_path(&image)).unwrap();

        let (sessions, writer) = (SessionRegistry::default(), Arc::new(SidecarWriter::start()));
        let states = Arc::default();
        assert!(open(&sessions, &writer, &image, &states).readonly);

        let session = sessions.get("s1").unwrap();
        assert_eq!(
            session.params().params.0,
            json!({"tone": {"shadows": 40}}),
            "{field}: readable params are shown"
        );
        let set = session.set_params(&json!({"vibrance": 1}), None, None);
        assert_eq!(set.unwrap_err().code, ErrorCode::SidecarNewer);
        let reset = session.reset_params(&ResetScope::All);
        assert_eq!(reset.unwrap_err().code, ErrorCode::SidecarNewer);
        assert_eq!(session.version(), 0);

        close_session(&sessions, &writer, "s1").unwrap();
        assert_eq!(std::fs::read(sidecar_path(&image)).unwrap(), bytes);
        assert_eq!(
            *states.lock().unwrap(),
            [DevSidecarState {
                session_id: "s1".into(),
                state: SidecarSaveState::Readonly,
                reason: Some(SidecarReason::Newer),
                saved_at: None,
            }]
        );
    }
}

const IMAGE_ENV: &str = "LITERAW_P13_08_IMAGE";

/// Drags a slider until killed, printing `<value> <ms since start>` after each patch.
#[test]
#[ignore = "child process of kill_while_dragging_keeps_recent_state"]
fn drag_child() {
    let image = PathBuf::from(std::env::var_os(IMAGE_ENV).unwrap());
    let (sessions, writer) = (SessionRegistry::default(), Arc::new(SidecarWriter::start()));
    open(&sessions, &writer, &image, &Arc::default());
    let start = Instant::now();
    for shadows in 1..=100 {
        set(&sessions, &json!({"tone": {"shadows": shadows}}));
        println!("drag {shadows} {}", start.elapsed().as_millis());
        std::thread::sleep(Duration::from_millis(100));
    }
}

// TC-INT-IO-002: kill -9 while a slider is dragged leaves a whole sidecar at most 2 s behind
// (AC-P13-22).
#[test]
fn kill_while_dragging_keeps_recent_state() {
    let dir = TempDir::new("kill");
    let image = dir.0.join("IMG_0001.RAF");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "drag_child", "--ignored", "--nocapture"])
        .env(IMAGE_ENV, &image)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let times: Vec<u64> = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map(Result::unwrap)
        // libtest may put its own text before the first line.
        .filter_map(|l| l.rsplit_once(' ')?.1.parse().ok())
        .take(55)
        .collect();
    child.kill().unwrap();
    child.wait().unwrap();

    assert_eq!(times.len(), 55);
    let saved = on_disk(&image)["params"]["tone"]["shadows"]
        .as_u64()
        .unwrap();
    // `times[n]` is when value n + 1 was set, so this is the age of the first value not on disk.
    let lost = times.get(usize::try_from(saved).unwrap());
    let lag = lost.map_or(0, |t| times[54] - t);
    // 250 ms: the write itself and a loaded CI runner.
    assert!(lag <= 2_250, "disk is {lag} ms behind (saved {saved})");
}
