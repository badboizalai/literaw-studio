//! T-P13-11 — `dev_undo/redo/history_list/history_goto` through an open session (REQ-P13-19).
//! The commands only add Tauri `State` and `ipc_guard` around the calls made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::events::{ChangeSource, DevParamsChanged};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::history_commands::DevHistoryChanged;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_core::graph::Roi;
use literaw_core::params::{ResetScope, SourceKind};
use literaw_io::sidecar::{SidecarWriter, SourceInfo, sidecar_path};
use proptest::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    dir: PathBuf,
    session: Arc<EditSession>,
    writer: Arc<SidecarWriter>,
    history: Arc<Mutex<Vec<DevHistoryChanged>>>,
    params: Arc<Mutex<Vec<DevParamsChanged>>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("literaw-p13-11-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    open(dir)
}

fn open(dir: PathBuf) -> Fixture {
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let history = Arc::new(Mutex::new(Vec::new()));
    let params = Arc::new(Mutex::new(Vec::new()));
    let (history_sink, params_sink) = (history.clone(), params.clone());
    let image = dir.join("IMG_0001.RAF");
    let view = Roi {
        x: 0,
        y: 0,
        w: 64,
        h: 64,
    };
    open_session(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "s1".into(),
            image_id: "img1".into(),
            image: &image,
            source: SourceInfo {
                filename: "IMG_0001.RAF".into(),
                size: 4,
                fast_hash: "blake3:abcd".into(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (view, 1),
            stamp: "20261222T000000",
        },
        move |e| params_sink.lock().unwrap().push(e),
        |_| {},
        move |e| history_sink.lock().unwrap().push(e),
    )
    .unwrap();
    Fixture {
        dir,
        session: sessions.get("s1").unwrap(),
        writer,
        history,
        params,
    }
}

impl Fixture {
    /// One History entry per call: a unique key keeps the 800 ms coalescing out of the way.
    fn set(&self, patch: &Value) {
        static KEY: AtomicU32 = AtomicU32::new(0);
        let key = KEY.fetch_add(1, Ordering::Relaxed).to_string();
        self.session.set_params(patch, None, Some(key)).unwrap();
    }

    fn params_now(&self) -> Value {
        self.session.params().params.0
    }

    fn last_history(&self) -> (u32, u32, bool, bool) {
        let e = self.history.lock().unwrap().last().cloned().unwrap();
        assert_eq!(e.session_id, "s1");
        (e.head, e.count, e.can_undo, e.can_redo)
    }

    fn head_on_disk(&self) -> Value {
        let image = self.dir.join("IMG_0001.RAF");
        self.writer.flush(&image, Duration::from_secs(5)).unwrap();
        let doc: Value =
            serde_json::from_slice(&std::fs::read(sidecar_path(&image)).unwrap()).unwrap();
        doc["history"]["head"].clone()
    }
}

// TC-UNIT-SIDE-013: undo/redo return the new version and label, publish both events and save.
#[test]
fn undo_redo_publish_and_persist() {
    let f = fixture();
    f.set(&json!({"vibrance": 10}));
    let set_value = f.params_now();
    assert_eq!(f.last_history(), (1, 1, true, false));

    let undone = f.session.undo().unwrap();
    assert_eq!(undone.params_version, 2);
    assert_eq!(undone.label_key.as_deref(), Some("common.history.merged"));
    assert_eq!(f.params_now(), json!({}));
    assert_eq!(f.last_history(), (0, 1, false, true));
    assert_eq!(
        f.params.lock().unwrap().last().unwrap().source,
        ChangeSource::Undo
    );
    assert_eq!(f.head_on_disk(), json!(0));

    let redone = f.session.redo().unwrap();
    assert_eq!(redone.params_version, 3);
    assert_eq!(f.params_now(), set_value);
    assert_eq!(f.last_history(), (1, 1, true, false));

    // Nothing left to redo: no version, label or event.
    let events = f.history.lock().unwrap().len();
    let none = f.session.redo().unwrap();
    assert_eq!((none.params_version, none.label_key), (3, None));
    assert_eq!(f.history.lock().unwrap().len(), events);
}

// TC-UNIT-SIDE-013: list and goto; a jump that nets to the same params still moves and saves head.
#[test]
fn list_and_goto() {
    let f = fixture();
    f.set(&json!({"vibrance": 10}));
    let first = f.params_now();
    f.set(&json!({"vibrance": null}));

    let list = f.session.history_list();
    assert_eq!(list.head, 2);
    assert_eq!(list.entries.len(), 2);
    assert_eq!(list.entries[0].source, "ui");
    assert!(list.entries[0].i < list.entries[1].i);

    assert_eq!(f.session.history_goto(0).unwrap().params_version, 2);
    assert_eq!(f.last_history(), (0, 2, false, true));
    assert_eq!(f.head_on_disk(), json!(0));

    assert_eq!(f.session.history_goto(1).unwrap().params_version, 3);
    assert_eq!(f.params_now(), first);

    let err = f.session.history_goto(3).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    assert_eq!(f.session.history_list().head, 1);
}

// History survives close and reopen, and can still be undone.
#[test]
fn reopened_history_undoes() {
    let f = fixture();
    f.set(&json!({"tone": {"shadows": 25}}));
    f.head_on_disk();
    let again = open(f.dir.clone());
    again.session.undo().unwrap();
    assert_eq!(again.params_now(), json!({}));
}

#[test]
fn newer_sidecar_refuses_history_changes() {
    let f = fixture();
    let image = f.dir.join("IMG_0001.RAF");
    std::fs::write(sidecar_path(&image), r#"{"schema_version": 99}"#).unwrap();
    let ro = open(f.dir.clone());
    assert_eq!(ro.session.undo().unwrap_err().code, ErrorCode::SidecarNewer);
    assert_eq!(
        ro.session.history_goto(0).unwrap_err().code,
        ErrorCode::SidecarNewer
    );
    assert!(ro.session.history_list().entries.is_empty());
}

#[derive(Debug, Clone)]
enum Op {
    Set(u8, i8),
    Reset,
    Undo,
    Redo,
    Goto(prop::sample::Index),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0..3u8, -2..3i8).prop_map(|(k, v)| Op::Set(k, v)),
        1 => Just(Op::Reset),
        2 => Just(Op::Undo),
        2 => Just(Op::Redo),
        1 => any::<prop::sample::Index>().prop_map(Op::Goto),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    // TC-UNIT-SIDE-013 (AC-P13-15), through the session: params and head match a Vec of states
    // after every step.
    #[test]
    fn session_history_matches_a_model(ops in prop::collection::vec(op(), 500)) {
        let f = fixture();
        let mut states = vec![f.params_now()];
        let mut head = 0usize;
        for op in ops {
            let before = f.params_now();
            let recorded = match op {
                Op::Set(k, v) => {
                    let patch = match k {
                        0 => json!({"vibrance": v}),
                        1 => json!({"saturation": v}),
                        _ => json!({"tone": {"shadows": v}}),
                    };
                    f.set(&patch);
                    true
                }
                Op::Reset => {
                    f.session.reset_params(&ResetScope::All).unwrap();
                    true
                }
                Op::Undo => {
                    f.session.undo().unwrap();
                    head = head.saturating_sub(1);
                    false
                }
                Op::Redo => {
                    f.session.redo().unwrap();
                    head = (head + 1).min(states.len() - 1);
                    false
                }
                Op::Goto(i) => {
                    head = i.index(states.len());
                    f.session.history_goto(u32::try_from(head).unwrap()).unwrap();
                    false
                }
            };
            if recorded && f.params_now() != before {
                states.truncate(head + 1);
                states.push(f.params_now());
                head += 1;
            }
            prop_assert_eq!(f.params_now(), states[head].clone());
            let list = f.session.history_list();
            prop_assert_eq!(list.head as usize, head);
            prop_assert_eq!(list.entries.len(), states.len() - 1);
        }
    }
}

// TC-PERF-SIDE-002: undo/redo without render ≤ 2 ms p95, over a 1 000-entry History.
#[test]
#[cfg_attr(debug_assertions, ignore = "timing: run with --release")]
fn undo_redo_p95_under_2_ms() {
    let f = fixture();
    for i in 0..1_000 {
        f.set(&json!({"vibrance": i % 2 + 1}));
    }
    let mut times: Vec<Duration> = (0..400)
        .map(|i| {
            let start = Instant::now();
            if i < 200 {
                f.session.undo().unwrap();
            } else {
                f.session.redo().unwrap();
            }
            start.elapsed()
        })
        .collect();
    times.sort();
    let p95 = times[times.len() * 95 / 100];
    println!("undo/redo p95 = {p95:?}");
    assert!(p95 <= Duration::from_millis(2), "p95 = {p95:?}");
}
