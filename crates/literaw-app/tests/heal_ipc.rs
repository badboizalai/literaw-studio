//! T-M06-11: `heal_*` History/atomicity, engine gate, task states, cancel, network and logs.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // small test images
#![allow(clippy::many_single_char_names)] // fixture, session and ops

use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_app::ipc::error::{ErrorCode, IpcError, ParamValue};
use literaw_app::ipc::events::{DevHealState, HealTaskState, RenderQuality};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::{EditSession, RenderOutcome};
use literaw_app::session::heal::{HealAddReq, HealMode};
use literaw_app::session::lens_db::LensDbHandle;
use literaw_app::session::open::{
    Decoded, FrameJob, ImageLoad, OpenRequest, open_image, open_session,
};
use literaw_core::compare::SourceFrame;
use literaw_core::graph::{DevelopExecutor, Quality, Roi};
use literaw_core::optics::ExifLensQuery;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_core::pyramid::PreviewPyramid;
use literaw_core::pyramid::cpu_ref::LinearImage;
use literaw_io::sidecar::{SidecarWriter, SourceInfo, sidecar_path};
use serde_json::{Value, json};

const SIZE: (u32, u32) = (600, 400);

fn pyramid() -> PreviewPyramid {
    let (w, h) = (SIZE.0 / 2, SIZE.1 / 2);
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let v = 0.2 + ((x * 7 + y * 13) % 31) as f32 / 200.0;
            [v, v * 0.9, v * 0.8, 0.0]
        })
        .collect();
    let mut pyramid = PreviewPyramid::new(SIZE.0, SIZE.1);
    pyramid.build_from(1, &LinearImage { w, h, data }).unwrap();
    pyramid
}

struct Fixture {
    dir: PathBuf,
    image: PathBuf,
    writer: Arc<SidecarWriter>,
    session: Arc<EditSession>,
    events: Arc<Mutex<Vec<DevHealState>>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn scratch() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("literaw-m06-11-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn request(image: &std::path::Path) -> OpenRequest<'_> {
    OpenRequest {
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
        stamp: "20261231T000000",
    }
}

fn fixture() -> Fixture {
    let dir = scratch();
    let image = dir.join("IMG_0001.RAF");
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    open_session(&sessions, &writer, request(&image), |_| {}, |_| {}, |_| {}).unwrap();
    let session = sessions.get("s1").unwrap();
    session.set_source_frame(SourceFrame {
        size: SIZE,
        exif: 1,
        focal_35mm: None,
    });
    session.set_pyramid(Arc::new(pyramid()));
    let events = watch(&session);
    Fixture {
        dir,
        image,
        writer,
        session,
        events,
    }
}

fn watch(session: &EditSession) -> Arc<Mutex<Vec<DevHealState>>> {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    session.watch_heal(move |e| sink.lock().unwrap().push(e));
    events
}

fn spot(mode: HealMode, at: [f32; 2]) -> HealAddReq {
    HealAddReq {
        mode,
        view_pt: at,
        r: 0.02,
        feather: None,
        opacity: None,
        source_view_pt: None,
        engine: None,
    }
}

fn reason(err: &IpcError) -> String {
    match err.params.as_ref().and_then(|p| p.get("reason")) {
        Some(ParamValue::Str(s)) => s.clone(),
        _ => String::new(),
    }
}

fn ops(s: &EditSession) -> Vec<Value> {
    s.params().params.0["heal"]["ops"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn states(events: &Mutex<Vec<DevHealState>>, op: &str) -> Vec<HealTaskState> {
    let list = events.lock().unwrap();
    list.iter()
        .filter(|e| e.op_id == op)
        .map(|e| e.state)
        .collect()
}

/// The default build refuses classic Remove (CHG-0076).
fn remove_locked() -> bool {
    let mut p = DevelopParams::default();
    p.heal.ops = vec![json!({"id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","mode":"remove",
        "shape":{"kind":"spot","c":[0.5,0.5],"r":0.02},"feather":50.0,"opacity":1.0,
        "enabled":true,"engine":"classic"})];
    DevelopExecutor::heal_engine_unavailable(&p)
}

// TC-INT-HEAL-001
#[test]
fn history_round_trip_and_one_entry_per_action() {
    let f = fixture();
    let s = &f.session;
    let a = s.heal_add(&spot(HealMode::Heal, [150.0, 150.0])).unwrap();
    let b = s.heal_add(&spot(HealMode::Clone, [300.0, 200.0])).unwrap();
    let manual = HealAddReq {
        source_view_pt: Some([500.0, 300.0]),
        ..spot(HealMode::Heal, [450.0, 250.0])
    };
    let c = s.heal_add(&manual).unwrap();
    let auto = a.source.unwrap();
    assert_eq!(auto.picked, "auto");
    assert!(auto.offset[0].hypot(auto.offset[1]) >= 2.0 * 0.02 - 1e-4);
    let picked = c.source.unwrap();
    assert_eq!(picked.picked, "manual");
    assert!((picked.offset[0] - 50.0 / 600.0).abs() < 1e-5);
    assert!(a.roi.w > 0 && b.roi.h > 0);
    let saved = ops(s);
    assert_eq!(saved.len(), 3);
    assert_eq!(s.history_list().entries.len(), 3);
    assert!(
        s.history_list()
            .entries
            .iter()
            .all(|e| e.label_key == "common.history.retouch_apply")
    );

    // Sidecar keeps ops and their order.
    f.writer.flush(&f.image, Duration::from_secs(5)).unwrap();
    let doc: Value =
        serde_json::from_slice(&std::fs::read(sidecar_path(&f.image)).unwrap()).unwrap();
    assert_eq!(doc["heal"]["ops"], Value::Array(saved.clone()));

    s.undo().unwrap();
    assert_eq!(ops(s), saved[..2]);
    s.redo().unwrap();
    assert_eq!(ops(s).len(), 3);

    // A no-op keeps the version and History.
    let version = s.version();
    s.heal_update(&a.op_id, &json!({"enabled": true}), None)
        .unwrap();
    assert_eq!(s.version(), version);
    s.heal_update(&a.op_id, &json!({"enabled": false}), None)
        .unwrap();
    assert_eq!(s.history_list().entries.len(), 4);

    // One gesture is one entry.
    for x in [160.0, 170.0, 180.0] {
        s.heal_update(
            &b.op_id,
            &json!({"viewPt": [x, 200.0]}),
            Some("drag1".into()),
        )
        .unwrap();
    }
    assert_eq!(s.history_list().entries.len(), 5);
    let moved = &ops(s)[1]["shape"]["c"];
    assert!((moved[0].as_f64().unwrap() - 0.3).abs() < 1e-5);

    let before = ops(s)[1]["source"]["offset"].clone();
    let again = s.heal_pick_again(&b.op_id).unwrap();
    assert_ne!(json!(again.source.offset), before);

    let listed = s.heal_list().unwrap();
    assert_eq!(listed.ops.len(), 3);
    let target = listed.ops[1].target.unwrap();
    assert!((target[0] - 180.0).abs() < 0.5 && (target[1] - 200.0).abs() < 0.5);

    s.heal_remove_op(&c.op_id).unwrap();
    assert_eq!(ops(s).len(), 2);
    assert_eq!(s.heal_clear_all().unwrap().removed, 2);
    let version = s.version();
    assert_eq!(s.heal_clear_all().unwrap().removed, 0);
    assert_eq!(s.version(), version);
    assert_eq!(
        s.heal_remove_op(&c.op_id).unwrap_err().code,
        ErrorCode::NotFound
    );
}

// TC-INT-HEAL-001
#[test]
fn strokes_commit_one_entry_and_cancel_leaves_nothing() {
    let f = fixture();
    let s = &f.session;
    let begin = |mode| {
        s.heal_stroke_begin(&HealAddReq {
            source_view_pt: Some([300.0, 320.0]),
            ..spot(mode, [0.0, 0.0])
        })
        .unwrap()
        .stroke_id
    };
    let id = begin(HealMode::Clone);
    s.heal_stroke_append(&id, &[[100.0, 100.0, 1.0, 0.0], [200.0, 100.0, 1.0, 8.0]])
        .unwrap();
    assert!(ops(s).is_empty(), "a preview is not committed");
    s.heal_stroke_cancel(&id).unwrap();
    assert!(ops(s).is_empty() && s.history_list().entries.is_empty());
    assert_eq!(
        s.heal_stroke_end(&id).unwrap_err().code,
        ErrorCode::NotFound
    );

    let id = begin(HealMode::Clone);
    s.heal_stroke_append(&id, &[[100.0, 100.0, 1.0, 0.0]])
        .unwrap();
    s.heal_stroke_append(&id, &[[200.0, 120.0, 1.0, 16.0]])
        .unwrap();
    let added = s.heal_stroke_end(&id).unwrap();
    assert_eq!(s.history_list().entries.len(), 1);
    let op = &ops(s)[0];
    assert_eq!(op["shape"]["kind"], "stroke");
    assert!(added.roi.w >= 100);
    // The source offset is relative to the first point.
    let dx = op["source"]["offset"][0].as_f64().unwrap();
    assert!((dx - 200.0 / 600.0).abs() < 1e-4);

    let too_long = vec![[1.0f32, 1.0, 1.0, 0.0]; 257];
    let id = begin(HealMode::Clone);
    let err = s.heal_stroke_append(&id, &too_long).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
}

// TC-INT-HEAL-001
#[test]
fn engines_and_limits_are_refused_without_touching_history() {
    let f = fixture();
    let s = &f.session;
    let refused = |req: &HealAddReq| {
        let err = s.heal_add(req).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidArg);
        reason(&err)
    };
    let with_engine = |mode, engine: &str| HealAddReq {
        engine: Some(engine.into()),
        ..spot(mode, [300.0, 200.0])
    };
    assert_eq!(
        refused(&with_engine(HealMode::Remove, "ai")),
        "engine_unavailable"
    );
    assert_eq!(
        refused(&with_engine(HealMode::Heal, "classic")),
        "mode_engine_mismatch"
    );
    let big = HealAddReq {
        r: 0.3,
        ..spot(HealMode::Heal, [300.0, 200.0])
    };
    assert_eq!(refused(&big), "radius_out_of_range");
    let region = HealAddReq {
        r: 0.25,
        ..spot(HealMode::Remove, [300.0, 200.0])
    };
    assert_eq!(refused(&region), "region_too_large");
    let outside = HealAddReq {
        source_view_pt: Some([595.0, 395.0]),
        ..spot(HealMode::Clone, [300.0, 200.0])
    };
    assert_eq!(refused(&outside), "source_outside_image");
    assert!(ops(s).is_empty() && s.history_list().entries.is_empty());

    for engine in [None, Some("auto"), Some("classic")] {
        let req = HealAddReq {
            engine: engine.map(Into::into),
            ..spot(HealMode::Remove, [300.0, 200.0])
        };
        if remove_locked() {
            assert_eq!(refused(&req), "engine_unavailable");
        } else {
            s.heal_add(&req).unwrap();
            let last = ops(s).pop().unwrap();
            assert_eq!(last["engine"], "classic");
            assert!(last.get("source").is_none());
        }
    }
}

// TC-INT-HEAL-001
#[test]
fn the_thousand_and_first_op_is_refused() {
    let f = fixture();
    let s = &f.session;
    let op = |n: usize| {
        json!({"id": format!("{n:026}"), "mode":"clone",
            "shape":{"kind":"spot","c":[0.5,0.5],"r":0.01},"feather":50.0,"opacity":1.0,
            "enabled":true,"source":{"offset":[0.1,0.1],"picked":"manual"}})
    };
    let all: Vec<Value> = (0..1000).map(op).collect();
    s.set_params(&json!({"heal": {"ops": all}}), None, None)
        .unwrap();
    let version = s.version();
    let err = s
        .heal_add(&spot(HealMode::Heal, [300.0, 200.0]))
        .unwrap_err();
    assert_eq!(reason(&err), "too_many_ops");
    assert!(matches!(
        err.params.as_ref().unwrap().get("max"),
        Some(ParamValue::Num(n)) if (*n - 1000.0).abs() < f64::EPSILON
    ));
    assert_eq!(s.version(), version);
}

// TC-INT-HEAL-003
#[test]
fn task_states_follow_renders_and_stale_results_are_dropped() {
    let f = fixture();
    let s = &f.session;
    let a = s.heal_add(&spot(HealMode::Heal, [150.0, 150.0])).unwrap();
    assert_eq!(a.state, HealTaskState::Computing);
    let first = a.params_version;
    s.heal_update(&a.op_id, &json!({"r": 0.03}), None).unwrap();
    let second = s.version();

    // A render of the replaced version says nothing about the op.
    s.heal_rendered(RenderQuality::Settled, first, 90);
    assert_eq!(states(&f.events, &a.op_id), [HealTaskState::Computing; 2]);
    s.heal_rendered(RenderQuality::Interactive, second, 91);
    s.heal_rendered(RenderQuality::Settled, second, 92);
    s.heal_rendered(RenderQuality::Settled, second, 93);
    assert_eq!(
        states(&f.events, &a.op_id)[2..],
        [HealTaskState::Preview, HealTaskState::Settled]
    );
    let events = f.events.lock().unwrap().clone();
    assert_eq!(events.last().unwrap().generation, 92);
    assert_eq!(events.last().unwrap().params_version, second);
    assert!(events[0].generation < events[1].generation);

    // Undo drops a pending op.
    let b = s.heal_add(&spot(HealMode::Clone, [300.0, 200.0])).unwrap();
    s.undo().unwrap();
    s.heal_rendered(RenderQuality::Settled, s.version(), 94);
    assert_eq!(
        states(&f.events, &b.op_id),
        [HealTaskState::Computing, HealTaskState::Cancelled]
    );
}

// TC-INT-HEAL-003
#[test]
fn cancel_stops_the_running_job_within_200_ms_and_keeps_the_op() {
    let f = fixture();
    let s = &f.session;
    let a = s.heal_add(&spot(HealMode::Heal, [150.0, 150.0])).unwrap();
    let job = s
        .scheduler()
        .next(Duration::from_secs(1))
        .expect("render of the edit");
    let started = Instant::now();
    s.heal_cancel(&a.op_id).unwrap();
    assert!(job.cancel.is_cancelled());
    assert!(started.elapsed() < Duration::from_millis(200));
    assert_eq!(
        states(&f.events, &a.op_id),
        [HealTaskState::Computing, HealTaskState::Cancelled]
    );
    assert_eq!(ops(s).len(), 1);
    assert_eq!(s.history_list().entries.len(), 1);
    s.heal_rendered(RenderQuality::Settled, s.version(), 99);
    assert_eq!(states(&f.events, &a.op_id).len(), 2);
    // Nothing left to cancel.
    s.heal_cancel(&a.op_id).unwrap();
    assert_eq!(states(&f.events, &a.op_id).len(), 2);
    assert_eq!(
        s.heal_cancel("missing").unwrap_err().code,
        ErrorCode::NotFound
    );
}

// TC-INT-HEAL-003: the render loop reports the tasks.
#[test]
fn the_render_thread_settles_the_task() {
    let dir = scratch();
    let image = dir.join("IMG_0001.RAF");
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let (tx, rx) = mpsc::channel();
    let fail = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let failing = fail.clone();
    open_image(
        &sessions,
        &writer,
        request(&image),
        |_| {},
        |_| {},
        |_| {},
        ImageLoad {
            lens_db: LensDbHandle::start(Vec::new()),
            decode: |_: &_| {
                Ok(Decoded {
                    pyramid: pyramid(),
                    exif: ExifLensQuery {
                        cam_maker: String::new(),
                        cam_model: String::new(),
                        lens_model: None,
                        focal_mm: None,
                        focal35_mm: None,
                        aperture: None,
                        distance_m: None,
                    },
                })
            },
            render: move |_: &PreviewPyramid, job: &FrameJob<'_>| {
                if job.req.quality == Quality::Settled {
                    let _ = tx.send(job.req.rev);
                }
                if failing.load(Ordering::SeqCst) {
                    return Err(literaw_core::graph::ExecError::Oom);
                }
                Ok(RenderOutcome::default())
            },
            on_render_state: |_| {},
            on_failed: |e| panic!("{e:?}"),
        },
    )
    .unwrap();
    rx.recv_timeout(Duration::from_secs(5))
        .expect("first frame");
    let session = sessions.get("s1").unwrap();
    let events = watch(&session);
    let wait = |op: &str, want: HealTaskState| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while states(&events, op).last() != Some(&want) {
            assert!(Instant::now() < deadline, "{:?}", states(&events, op));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let a = session
        .heal_add(&spot(HealMode::Heal, [150.0, 150.0]))
        .unwrap();
    wait(&a.op_id, HealTaskState::Settled);

    fail.store(true, Ordering::SeqCst);
    let b = session
        .heal_add(&spot(HealMode::Clone, [300.0, 200.0]))
        .unwrap();
    wait(&b.op_id, HealTaskState::Failed);
    assert!(!states(&events, &b.op_id).contains(&HealTaskState::Settled));
    let list = events.lock().unwrap();
    let error = list.last().unwrap().error.as_ref().unwrap();
    assert_eq!(error.code, ErrorCode::Oom);
    drop(list);
    sessions.close("s1");
    let _ = std::fs::remove_dir_all(&dir);
}

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Write for Logs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

const FLOW: &str = "LITERAW_HEAL_FLOW";

/// 50 operations with a `trace` subscriber; prints nothing but the log it captured.
fn flow() {
    let logs = Logs::default();
    let sink = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || sink.clone())
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();
    let f = fixture();
    let s = &f.session;
    for n in 0..50 {
        let mode = if n % 2 == 0 {
            HealMode::Heal
        } else {
            HealMode::Clone
        };
        let at = [120.5 + n as f32 * 7.0, 137.25];
        let added = s.heal_add(&spot(mode, at)).unwrap();
        s.heal_update(&added.op_id, &json!({"viewPt": [411.625, 213.375]}), None)
            .unwrap();
    }
    f.writer.flush(&f.image, Duration::from_secs(5)).unwrap();
    let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    let dir = f.dir.to_string_lossy().into_owned();
    for secret in ["120.5", "137.25", "411.625", "213.375", dir.as_str()] {
        assert!(!text.contains(secret), "log holds {secret}");
    }
}

// TC-INT-HEAL-007: run in a child process with every proxy pointed at a counting listener.
#[test]
fn fifty_operations_open_no_connection_and_log_no_coordinates() {
    if std::env::var_os(FLOW).is_some() {
        flow();
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let proxy = format!("http://{}", listener.local_addr().unwrap());
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "fifty_operations_open_no_connection_and_log_no_coordinates",
        ])
        .env(FLOW, "1")
        .env("HTTP_PROXY", &proxy)
        .env("HTTPS_PROXY", &proxy)
        .env("ALL_PROXY", &proxy)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(listener.accept().is_err(), "something connected");
}
