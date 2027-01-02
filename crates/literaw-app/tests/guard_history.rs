//! Guardrail actions and dismissals through the real EditSession and sidecar.
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use literaw_app::export::job::{ExportImage, start};
use literaw_app::export::pipeline::PendingOutput;
use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobRegistry};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::close::close_session;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_core::graph::Roi;
use literaw_core::guard::{
    Action, ActionMeasurements, FaceInputs, GuardInputs, ResolvedContext, Rule, Severity, resolve,
};
use literaw_core::params::SourceKind;
use literaw_io::sidecar::{SidecarWriter, SourceInfo, sidecar_path, update_meta};
use literaw_retouch::{liquify::LiquifyMetrics, skin::metrics::SkinMetrics};
use serde_json::{Value, json};

const FACE: &str = "0000000000000001";
const WAIT: Duration = Duration::from_secs(5);

fn wedding() -> ResolvedContext {
    resolve(
        "wedding",
        Some(&json!({
            "retouch_level_default": 2,
            "default_smoothing_pct": 35,
            "liquify_max_pct": {"face": 4, "eye": 5, "body": 3},
            "grain_level": 1,
            "max_delta_L": 8
        })),
        None,
    )
    .context
}

fn source() -> SourceInfo {
    SourceInfo {
        filename: "portrait.raf".into(),
        size: 4,
        fast_hash: "blake3:abcd".into(),
        kind: SourceKind::Raw,
        camera: None,
        orientation: None,
        extra: serde_json::Map::default(),
    }
}

fn open(sessions: &SessionRegistry, image: &Path, writer: &Arc<SidecarWriter>) -> Arc<EditSession> {
    open_session(
        sessions,
        writer,
        OpenRequest {
            session_id: "s1".into(),
            image_id: "portrait".into(),
            image,
            source: source(),
            view: (
                Roi {
                    x: 0,
                    y: 0,
                    w: 64,
                    h: 64,
                },
                1,
            ),
            stamp: "20270102T000000",
        },
        |_| {},
        |_| {},
        |_| {},
    )
    .unwrap();
    sessions.get("s1").unwrap()
}

fn evaluate(session: &EditSession, trs: f32, amount: u8, eye: f32) -> Vec<(Rule, Severity)> {
    let version = session.version();
    let ctx = wedding();
    let inputs = GuardInputs {
        faces: vec![FaceInputs {
            face_id: FACE.into(),
            skin: Some(SkinMetrics {
                trs,
                trs_reliable: true,
                smoothing_pct: amount,
                ..Default::default()
            }),
            features: None,
            liquify: Some(LiquifyMetrics {
                eye_pct: [eye; 3],
                ..Default::default()
            }),
            skin_line_dev_deg: None,
        }],
        batch: None,
        image_line_bend_count: None,
        grain_amount: None,
    };
    assert!(session.update_guard(version, ctx, &inputs));
    session
        .guard_warnings(&ActionMeasurements::default())
        .into_iter()
        .map(|warning| (warning.rule, warning.severity))
        .collect()
}

fn skin_layer(face_id: &str, id: &str, amount: u8, texture: u8) -> Value {
    json!({
        "id": id, "type": "skin_smooth", "enabled": true,
        "face_ref": {"faceId": face_id, "bboxNorm": [0.1, 0.1, 0.5, 0.5]},
        "ai": {"task": "face_parts", "classes": ["face_skin"], "model": "m03@1", "capability": "cpu"},
        "params": {"mode": "highpass", "amount": amount, "texture": texture}
    })
}

struct Events(mpsc::Sender<JobEvent>);
impl JobEventSink for Events {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send(event);
    }
}

fn export_while_warned(session: &EditSession, output: &Path) {
    let (send, recv) = mpsc::channel();
    let jobs = JobRegistry::with_sink(Arc::new(Events(send)));
    let dest = output.to_path_buf();
    start(
        &jobs,
        vec![ExportImage::from_session(session)],
        4_000_000_000,
        |_, _| Ok(()),
        move |image, (), _| {
            assert_eq!(image.params().retouch.layers[0]["params"]["amount"], 62);
            let dest = dest.clone();
            Ok(Some(PendingOutput::from_fn(move || {
                std::fs::write(dest, b"export complete").map_err(|_| ErrorCode::Unknown)
            })))
        },
    )
    .unwrap();
    loop {
        match recv.recv_timeout(WAIT).unwrap() {
            JobEvent::Done(_) => break,
            JobEvent::Failed(event) => panic!("{event:?}"),
            JobEvent::Cancelled(_) => panic!("export cancelled"),
            _ => {}
        }
    }
    assert_eq!(std::fs::read(output).unwrap(), b"export complete");
}

// TC-INT-GRD-002 — save and export with a red warning; preview, reject stale, apply and undo once.
#[test]
fn guard_action_is_a_versioned_single_history_edit() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("portrait.raf");
    std::fs::write(&image, b"test").unwrap();
    let writer = Arc::new(SidecarWriter::start());
    update_meta(&writer, &image, &source(), |meta| {
        meta.context_id = Some("wedding".into());
    })
    .unwrap();
    let sessions = SessionRegistry::default();
    let session = open(&sessions, &image, &writer);
    let layers = [
        skin_layer(FACE, "r1", 62, 40),
        skin_layer("0000000000000002", "r2", 27, 55),
    ];
    session
        .set_params(&json!({"retouch":{"layers":layers}}), None, None)
        .unwrap();
    assert_eq!(
        evaluate(&session, 0.1, 62, 0.0),
        vec![(Rule::G02, Severity::Red)]
    );
    writer.flush(&image, WAIT).unwrap();
    let persisted: Value =
        serde_json::from_slice(&std::fs::read(sidecar_path(&image)).unwrap()).unwrap();
    assert_eq!(persisted["retouch"]["layers"][0]["params"]["amount"], 62);
    export_while_warned(&session, &dir.path().join("export.bin"));

    let measurements = ActionMeasurements::default();
    assert_eq!(
        evaluate(&session, 0.8, 62, 0.0),
        vec![(Rule::G01, Severity::Yellow)]
    );
    let old = session
        .preview_guard_action(Rule::G01, Some(FACE), Action::Natural, &measurements)
        .unwrap();
    assert!(
        old.diff
            .iter()
            .any(|d| d.path == "/retouch/layers/0/params/amount" && d.from == 62 && d.to == 35)
    );
    assert!(
        old.diff
            .iter()
            .any(|d| d.path == "/retouch/layers/0/params/texture" && d.from == 40 && d.to == 70)
    );
    assert_eq!(session.history_list().head, 1);
    assert_eq!(
        session.params().params.0["retouch"]["layers"][0]["params"]["amount"],
        62
    );
    session
        .set_params(&json!({"vibrance": 10}), None, None)
        .unwrap();
    assert_eq!(
        session
            .commit_guard_action(Rule::G01, Some(FACE), Action::Natural, old.params_version)
            .unwrap_err()
            .code,
        ErrorCode::InvalidState
    );

    evaluate(&session, 0.8, 62, 0.0);
    let version = session.version();
    assert_eq!(
        session
            .commit_guard_action(Rule::G01, Some(FACE), Action::Natural, version)
            .unwrap_err()
            .code,
        ErrorCode::InvalidState
    );
    session
        .preview_guard_action(Rule::G01, Some(FACE), Action::Natural, &measurements)
        .unwrap();
    assert!(evaluate(&session, 0.8, 35, 0.0).is_empty());
    assert_eq!(
        session
            .commit_guard_action(Rule::G01, Some(FACE), Action::Natural, version)
            .unwrap_err()
            .code,
        ErrorCode::InvalidState
    );
    evaluate(&session, 0.8, 62, 0.0);
    let restore = session
        .preview_guard_action(Rule::G01, Some(FACE), Action::RestoreTexture, &measurements)
        .unwrap();
    assert_eq!(restore.diff.len(), 1);
    assert_eq!(restore.diff[0].to, 55);
    let preview = session
        .preview_guard_action(Rule::G01, Some(FACE), Action::Natural, &measurements)
        .unwrap();
    evaluate(&session, 0.8, 62, 0.0);
    let before = session.params().params.0;
    let head = session.history_list().head;
    session
        .commit_guard_action(
            Rule::G01,
            Some(FACE),
            Action::Natural,
            preview.params_version,
        )
        .unwrap();
    let changed = session.params().params.0;
    assert_eq!(
        changed["retouch"]["layers"][1],
        before["retouch"]["layers"][1]
    );
    assert_eq!(
        changed["retouch"]["layers"][0]["ai"],
        before["retouch"]["layers"][0]["ai"]
    );
    assert_eq!(session.history_list().head, head + 1);
    assert!(evaluate(&session, 0.8, 35, 0.0).is_empty());
    assert_eq!(
        session.undo().unwrap().label_key.as_deref(),
        Some("common.history.guard_natural")
    );
    assert_eq!(session.params().params.0, before);
    assert_eq!(session.history_list().head, head);
}

// TC-INT-GRD-003 — dismiss keeps its current severity in memory and expires with the session.
#[test]
fn dismiss_is_session_local_and_respects_escalation() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("portrait.raf");
    std::fs::write(&image, b"test").unwrap();
    let writer = Arc::new(SidecarWriter::start());
    update_meta(&writer, &image, &source(), |meta| {
        meta.context_id = Some("wedding".into());
    })
    .unwrap();
    let sessions = SessionRegistry::default();
    let session = open(&sessions, &image, &writer);
    let sidecar = sidecar_path(&image);
    let bytes = std::fs::read(&sidecar).unwrap();
    assert_eq!(
        evaluate(&session, 0.4, 62, 6.0),
        vec![(Rule::G01, Severity::Yellow), (Rule::G03, Severity::Yellow)]
    );
    session.dismiss_guard(Rule::G01, Some(FACE)).unwrap();
    session.dismiss_guard(Rule::G03, Some(FACE)).unwrap();
    assert!(
        session
            .guard_warnings(&ActionMeasurements::default())
            .is_empty()
    );
    assert!(evaluate(&session, 0.3, 65, 7.0).is_empty());
    assert_eq!(
        evaluate(&session, 0.1, 65, 13.0),
        vec![(Rule::G02, Severity::Red), (Rule::G03, Severity::Red)]
    );
    assert_eq!(session.version(), 0);
    assert_eq!(session.history_list().head, 0);
    close_session(&sessions, &writer, session.id()).unwrap();
    assert!(
        session
            .guard_warnings(&ActionMeasurements::default())
            .is_empty()
    );
    drop(session);
    assert_eq!(std::fs::read(&sidecar).unwrap(), bytes);
    let again = open(&sessions, &image, &writer);
    assert_eq!(
        evaluate(&again, 0.4, 62, 6.0),
        vec![(Rule::G01, Severity::Yellow), (Rule::G03, Severity::Yellow)]
    );
}
