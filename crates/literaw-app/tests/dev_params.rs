//! TC-INT-IPC-003: `dev_get/set/reset_params` through the session registry (AC-P02-05, AC-P02-06).
//! The commands only add Tauri `State` and `ipc_guard` around the calls made here.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use literaw_app::ipc::error::{ErrorCode, IpcError};
use literaw_app::ipc::events::{ChangeSource, DevParamsChanged};
use literaw_app::ipc::guard::ipc_guard_with_request;
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::commands::ResetScopeDto;
use literaw_app::session::edit_session::EditSession;
use literaw_core::graph::{Quality, Roi};
use literaw_core::params::{DevelopParams, ParamChange, ParamStore, SourceKind};
use proptest::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    sessions: SessionRegistry,
    changes: Receiver<ParamChange>,
    events: Receiver<DevParamsChanged>,
}

fn fixture() -> Fixture {
    let sessions = SessionRegistry::default();
    let (history, changes) = channel();
    let (event_tx, events) = channel();
    let kind = SourceKind::Raw;
    let view = Roi {
        x: 0,
        y: 0,
        w: 64,
        h: 64,
    };
    sessions.open(EditSession::new(
        "s1",
        "img1",
        ParamStore::new(DevelopParams::defaults_for(kind), kind),
        (view, 1),
        history,
        move |event| {
            // Tests count the received events, so a lost one shows.
            let _ = event_tx.send(event);
        },
    ));
    Fixture {
        sessions,
        changes,
        events,
    }
}

fn set(sessions: &SessionRegistry, patch: &Value) -> Result<u32, IpcError> {
    let version = sessions.get("s1")?.set_params(patch, None, None)?;
    Ok(version.params_version)
}

fn reset(
    sessions: &SessionRegistry,
    scope: ResetScopeDto,
    path: Option<&str>,
) -> Result<u32, IpcError> {
    let scope = scope.with_path(path)?;
    Ok(sessions.get("s1")?.reset_params(&scope)?.params_version)
}

// TC-INT-IPC-003 (AC-P02-05): one version, one ParamChange, one event and one render per patch.
#[test]
fn patch_publishes_once_and_a_bad_patch_publishes_nothing() {
    let f = fixture();
    for v in 1..=7 {
        assert_eq!(set(&f.sessions, &json!({"vibrance": v})), Ok(v));
    }
    assert_eq!(f.changes.try_iter().count(), 7);
    assert_eq!(f.events.try_iter().count(), 7);

    assert_eq!(set(&f.sessions, &json!({"tone": {"shadows": 25}})), Ok(8));
    let changes: Vec<_> = f.changes.try_iter().collect();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].changed_paths, ["/tone/shadows"]);
    let event = DevParamsChanged {
        session_id: "s1".into(),
        version: 8,
        source: ChangeSource::Ui,
    };
    assert_eq!(f.events.try_iter().collect::<Vec<_>>(), [event]);
    let session = f.sessions.get("s1").expect("open");
    let job = session.scheduler().next(Duration::ZERO).expect("render");
    assert_eq!((job.req.rev, job.req.quality), (8, Quality::Interactive));

    let bad = json!({"tone": {"shadows": 250, "highlights": 10}});
    let err = set(&f.sessions, &bad).expect_err("out of range");
    let err = serde_json::to_value(err).expect("ser");
    assert_eq!(err["code"], "E_INVALID_ARG");
    assert_eq!(err["messageKey"], "common.error.invalid_arg");
    assert_eq!(
        err["params"],
        json!({"path": "/tone/shadows", "min": -100.0, "max": 100.0})
    );
    let now = session.params();
    assert_eq!(now.params_version, 8);
    assert_eq!(now.params.0["tone"], json!({"shadows": 25}));
    assert_eq!(f.changes.try_iter().count(), 0);
    assert_eq!(f.events.try_iter().count(), 0);
    assert!(session.scheduler().next(Duration::ZERO).is_none());
}

// TC-INT-IPC-003 (AC-P02-06): reset is a normal change with its own source.
#[test]
fn reset_section_leaf_and_all() {
    let f = fixture();
    let edit = json!({"tone": {"shadows": 25, "blacks": 5}, "exposure": {"ev": 1.0}});
    set(&f.sessions, &edit).expect("valid patch");
    let section = ResetScopeDto::Section;
    assert_eq!(reset(&f.sessions, section, Some("/tone/blacks")), Ok(2));
    assert_eq!(reset(&f.sessions, section, Some("tone")), Ok(3));
    let session = f.sessions.get("s1").expect("open");
    assert_eq!(session.params().params.0, json!({"exposure": {"ev": 1.0}}));
    assert_eq!(reset(&f.sessions, ResetScopeDto::All, None), Ok(4));
    assert_eq!(session.params().params.0, json!({}));
    let sources: Vec<_> = f.events.try_iter().map(|e| e.source).collect();
    assert_eq!(sources[1..], [ChangeSource::Reset; 3]);

    for path in [None, Some("nope"), Some("")] {
        let err = reset(&f.sessions, section, path).expect_err("bad path");
        assert_eq!(err.code, ErrorCode::InvalidArg);
    }
    assert_eq!(session.version(), 4);
}

#[test]
fn closed_session_is_not_found() {
    let f = fixture();
    f.sessions.close("s1");
    let err = set(&f.sessions, &json!({})).expect_err("closed");
    assert_eq!(err.code, ErrorCode::NotFound);
}

fn arb_json() -> impl Strategy<Value = Value> {
    let key = prop_oneof![
        prop::sample::select(vec![
            "tone", "shadows", "curve", "rgb", "look", "lut_id", "masks", "vibrance", "geometry",
            "crop", "x",
        ])
        .prop_map(str::to_owned),
        ".{0,6}",
    ];
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<f64>().prop_map(Value::from),
        (-200i32..200).prop_map(Value::from),
        ".{0,8}".prop_map(Value::from),
    ];
    leaf.prop_recursive(4, 32, 6, move |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Value::from),
            prop::collection::btree_map(key.clone(), inner, 0..6)
                .prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

proptest! {
    // TC-INT-IPC-003 (SPEC-F04 REQ-F04-16): any JSON gives Ok or E_INVALID_ARG{path}; a panic
    // would come out of the guard as E_UNKNOWN.
    #[test]
    fn any_json_patch_is_ok_or_invalid_arg(patch in arb_json()) {
        let f = fixture();
        let result = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
            .block_on(ipc_guard_with_request("dev_set_params", &patch, || async {
                set(&f.sessions, &patch)
            }));
        let version = f.sessions.get("s1").expect("open").version();
        match result {
            Ok(v) => prop_assert_eq!(v, version),
            Err(e) => {
                prop_assert_eq!(e.code, ErrorCode::InvalidArg);
                prop_assert!(e.params.is_some_and(|p| p.contains_key("path")));
                prop_assert_eq!(version, 0);
            }
        }
    }
}
