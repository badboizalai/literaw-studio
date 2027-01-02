//! Event payload size and per-session version monotonicity tests (SPEC-F04, T-F04-05).
//! Covers TC-UNIT-IPC-006 (event size ≤ 16 KB) and TC-UNIT-IPC-005 (monotonic session version).

use literaw_app::ipc::ai::{AiLicenses, AiModelStateDto};
use literaw_app::ipc::error::{ErrorCode, IpcError, ParamValue};
use literaw_app::ipc::events::{
    AiChangeReason, AiModelReady, AiModelRequired, AiModelState, AiRuntimeChanged,
    AppLocaleChanged, AppOpenPaths, ChangeSource, DegradeReason, DevDegraded, DevHealState,
    DevMaskState, DevOpenFailed, DevParamsChanged, DevRenderState, HealTaskState, LutMissingGate,
    MAX_EVENT_PAYLOAD, MaskAiState, ParamsVersion, REGISTERED_EVENT_NAMES, RenderPhase,
    RenderQuality, SessionVersions, SettingsChanged, check_event_size, serialized_event_size,
};
use literaw_app::ipc::events::{DevGuardBatch, DevGuardChanged, DevGuardLimit, DevGuardMeter};
use literaw_app::ipc::retouch_guardrails::{
    GuardAction, GuardLimitItem, GuardLimitReport, GuardLimitSource, GuardMeterBars, GuardRule,
    GuardSeverity, GuardWarning,
};
use literaw_app::session::events::{DevSidecarState, SidecarReason, SidecarSaveState};
use literaw_app::shell::open_paths::batches;
use literaw_core::nodes::look::resolve::{FILM_SIM_PTR, LUT_ID_PTR};
use literaw_core::params::Look;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;
use tauri_specta::Event;

// TC-UNIT-IPC-006: every registered event fits within MAX_EVENT_PAYLOAD (16 KB)
// even with its largest valid payload, and exposes the exact `<group>://<name>` wire name.
#[test]
#[allow(clippy::too_many_lines)] // one literal per registered event
fn registered_events_fit_within_16kb_limit() {
    let max_session_id = "s_".to_owned() + &"a".repeat(62);

    let dev_params_max = DevParamsChanged {
        session_id: max_session_id.clone(),
        version: u32::MAX,
        source: ChangeSource::Snapshot,
    };
    assert_eq!(
        serialized_event_size(&dev_params_max).expect("size"),
        serde_json::to_vec(&dev_params_max).expect("vec").len()
    );
    let render_max = DevRenderState {
        session_id: max_session_id.clone(),
        state: RenderPhase::Rendering,
        quality: RenderQuality::Interactive,
        generation: u32::MAX,
        version: u32::MAX,
        ms: u32::MAX,
        out_of_bounds: true,
    };
    let wire = serde_json::to_value(&render_max).expect("serialize DevRenderState");
    assert_eq!(
        (&wire["state"], &wire["quality"]),
        (&"rendering".into(), &"interactive".into())
    );
    assert_eq!(
        (&wire["gen"], DevRenderState::NAME),
        (&u32::MAX.into(), "dev://render-state")
    );
    assert_eq!(wire["outOfBounds"], true);
    let dev_degraded_max = DevDegraded {
        session_id: max_session_id,
        reason: DegradeReason::LutMissing,
        path: Some(FILM_SIM_PTR.to_owned()),
    };
    // Realistic upper bound for a single settings update batch: 100 JSON Pointer paths.
    let settings_max = SettingsChanged {
        paths: (0..100)
            .map(|i| format!("/preferences/section_{i}/nested_option_key"))
            .collect(),
    };
    // Longest valid BCP-47 locale tag (e.g. zh-Hans-CN-x-custom).
    let locale_max = AppLocaleChanged {
        locale: "zh-Hans-CN-x-private-subtag".to_owned(),
    };

    let sidecar_max = DevSidecarState {
        session_id: dev_degraded_max.session_id.clone(),
        state: SidecarSaveState::Readonly,
        reason: Some(SidecarReason::Permission),
        saved_at: Some("2026-12-31T23:59:59Z".to_owned()),
    };

    let open_failed_max = DevOpenFailed {
        session_id: dev_degraded_max.session_id.clone(),
        error: IpcError::new(ErrorCode::DecodeUnsupportedCamera)
            .with_param("make", "m".repeat(64).as_str())
            .with_param("model", "m".repeat(64).as_str()),
    };

    let long = "m".repeat(128);
    let required_max = AiModelRequired {
        model_id: long.clone(),
        size_bytes: u32::MAX,
        license: AiLicenses {
            code: Some(long.clone()),
            weights: Some(long.clone()),
            dataset: Some(long.clone()),
        },
        attribution: Some("a".repeat(1024)),
        offline: true,
    };
    let ready_max = AiModelReady {
        model_id: long.clone(),
        version: long.clone(),
    };
    let state_max = AiModelState {
        model_id: long.clone(),
        state: AiModelStateDto::Downloading,
    };
    let runtime_max = AiRuntimeChanged {
        provider: "directml".to_owned(),
        adapter_name: Some(long.clone()),
        reason: AiChangeReason::Fp32Fallback,
        model_id: Some(long),
    };

    let mask_state_max = DevMaskState {
        session_id: "s".repeat(128),
        version: u32::MAX,
        mask_id: "m".repeat(16),
        state: MaskAiState::AiUnavailable,
        stroke_bytes: u32::MAX,
        budget_warn: false,
    };
    assert!(check_event_size(&mask_state_max).expect("serialize") <= 4096); // CHG-0083

    let heal_state_max = DevHealState {
        session_id: "s".repeat(128),
        op_id: "0".repeat(26),
        params_version: u32::MAX,
        generation: u32::MAX,
        state: HealTaskState::Failed,
        error: Some(IpcError::new(ErrorCode::Oom)),
    };

    let guard_warning = GuardWarning {
        rule: GuardRule::G13,
        severity: GuardSeverity::Yellow,
        face_id: Some("f".repeat(16)),
        metric: "qualifying_images".to_owned(),
        value: f32::MAX,
        threshold: f32::MAX,
        message_key: "common.warning.guard_g13".to_owned(),
        params: [("part".to_owned(), ParamValue::Str("m".repeat(32)))].into(),
        actions: vec![GuardAction::ReduceToLimit; 6],
    };
    let guard_changed_max = DevGuardChanged {
        session_id: "s".repeat(128),
        params_version: u32::MAX,
        // One face with every rule; the sender drops the tail of a longer list.
        warnings: vec![guard_warning.clone(); 13],
    };
    let guard_meter_max = DevGuardMeter {
        session_id: "s".repeat(128),
        params_version: u32::MAX,
        face_id: "f".repeat(32),
        bars: GuardMeterBars {
            skin: Some(f32::MAX),
            shape: Some(f32::MAX),
            color: Some(f32::MAX),
            features: Some(f32::MAX),
        },
        plastic: Some(f32::MAX),
    };
    let guard_limit_max = DevGuardLimit {
        session_id: "s".repeat(128),
        params_version: u32::MAX,
        report_id: "r".repeat(160),
        report: GuardLimitReport {
            source: GuardLimitSource::Natural,
            items: vec![
                GuardLimitItem {
                    face_id: Some("f".repeat(16)),
                    path: "/retouch/layers/999/params/amount".to_owned(),
                    requested: i32::MAX,
                    applied: i32::MIN,
                    reason_key: "common.guard.limit.reason_context_cap".to_owned(),
                    rule: None,
                };
                40
            ],
        },
    };
    let guard_batch_max = DevGuardBatch {
        batch_id: "j".repeat(128),
        warning: guard_warning,
    };

    // The largest event is a full batch (see `shell::open_paths::batches`).
    let open_paths_max: AppOpenPaths = batches(vec!["a".repeat(100); 400]).swap_remove(0);

    let sizes = [
        (
            DevGuardChanged::NAME,
            check_event_size(&guard_changed_max).expect("serialize DevGuardChanged"),
        ),
        (
            DevGuardMeter::NAME,
            check_event_size(&guard_meter_max).expect("serialize DevGuardMeter"),
        ),
        (
            DevGuardLimit::NAME,
            check_event_size(&guard_limit_max).expect("serialize DevGuardLimit"),
        ),
        (
            DevGuardBatch::NAME,
            check_event_size(&guard_batch_max).expect("serialize DevGuardBatch"),
        ),
        (
            DevHealState::NAME,
            check_event_size(&heal_state_max).expect("serialize DevHealState"),
        ),
        (
            DevMaskState::NAME,
            check_event_size(&mask_state_max).expect("serialize DevMaskState"),
        ),
        (
            AppOpenPaths::NAME,
            check_event_size(&open_paths_max).expect("serialize AppOpenPaths"),
        ),
        (
            AiModelRequired::NAME,
            check_event_size(&required_max).expect("serialize AiModelRequired"),
        ),
        (
            AiModelReady::NAME,
            check_event_size(&ready_max).expect("serialize AiModelReady"),
        ),
        (
            AiModelState::NAME,
            check_event_size(&state_max).expect("serialize AiModelState"),
        ),
        (
            AiRuntimeChanged::NAME,
            check_event_size(&runtime_max).expect("serialize AiRuntimeChanged"),
        ),
        (
            DevOpenFailed::NAME,
            check_event_size(&open_failed_max).expect("serialize DevOpenFailed"),
        ),
        (
            DevSidecarState::NAME,
            check_event_size(&sidecar_max).expect("serialize DevSidecarState"),
        ),
        (
            DevRenderState::NAME,
            check_event_size(&render_max).expect("serialize DevRenderState"),
        ),
        (
            DevParamsChanged::NAME,
            check_event_size(&dev_params_max).expect("serialize DevParamsChanged"),
        ),
        (
            DevDegraded::NAME,
            check_event_size(&dev_degraded_max).expect("serialize DevDegraded"),
        ),
        (
            SettingsChanged::NAME,
            check_event_size(&settings_max).expect("serialize SettingsChanged"),
        ),
        (
            AppLocaleChanged::NAME,
            check_event_size(&locale_max).expect("serialize AppLocaleChanged"),
        ),
    ];

    assert_eq!(sizes.len(), REGISTERED_EVENT_NAMES.len());
    let mut seen_names = BTreeSet::new();
    for (name, size) in sizes {
        assert!(
            name.contains("://"),
            "event name `{name}` must use `<group>://<name>` format"
        );
        assert!(
            REGISTERED_EVENT_NAMES.contains(&name),
            "event `{name}` missing from REGISTERED_EVENT_NAMES"
        );
        assert!(seen_names.insert(name), "duplicate event name `{name}`");
        assert!(
            size <= MAX_EVENT_PAYLOAD,
            "event `{name}` serialized size {size} exceeds {MAX_EVENT_PAYLOAD}"
        );
    }
}

// TC-UNIT-IPC-006: wire JSON uses camelCase fields and exact enum names from contracts/events.md.
#[test]
fn events_serialize_with_contract_wire_format() {
    let params_ev = DevParamsChanged {
        session_id: "sess-1".to_owned(),
        version: 42,
        source: ChangeSource::Ui,
    };
    let v = serde_json::to_value(&params_ev).expect("serialize DevParamsChanged");
    assert_eq!(v["sessionId"], "sess-1");
    assert_eq!(v["version"], 42);
    assert_eq!(v["source"], "ui");
    assert_eq!(DevParamsChanged::NAME, "dev://params-changed");

    let degraded_ev = DevDegraded {
        session_id: "sess-1".to_owned(),
        reason: DegradeReason::GpuSwitch,
        path: None,
    };
    let v = serde_json::to_value(&degraded_ev).expect("serialize DevDegraded");
    assert_eq!(v["sessionId"], "sess-1");
    assert_eq!(v["reason"], "gpu_switch");
    assert!(v.get("path").is_none());
    assert_eq!(DevDegraded::NAME, "dev://degraded");

    let settings_ev = SettingsChanged {
        paths: vec!["/ui/locale".to_owned()],
    };
    let v = serde_json::to_value(&settings_ev).expect("serialize SettingsChanged");
    assert_eq!(v["paths"], serde_json::json!(["/ui/locale"]));
    assert_eq!(SettingsChanged::NAME, "settings://changed");

    let locale_ev = AppLocaleChanged {
        locale: "vi".to_owned(),
    };
    let v = serde_json::to_value(&locale_ev).expect("serialize AppLocaleChanged");
    assert_eq!(v["locale"], "vi");
    assert_eq!(AppLocaleChanged::NAME, "app://locale-changed");

    let pv = serde_json::to_value(ParamsVersion { params_version: 7 }).expect("serialize");
    assert_eq!(pv["paramsVersion"], 7);
}

// TC-UNIT-IPC-006 (REQ-F04-09): oversized event trips debug_assert! in debug builds.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "exceeding")]
fn oversized_event_panics_in_debug() {
    let huge = SettingsChanged {
        paths: vec!["/x".repeat(MAX_EVENT_PAYLOAD)],
    };
    let _ = check_event_size(&huge);
}

// TC-UNIT-IPC-006 (REQ-F04-09): oversized event is not truncated in release builds.
#[cfg(not(debug_assertions))]
#[test]
fn oversized_event_warns_without_truncating_in_release() {
    let huge = SettingsChanged {
        paths: vec!["/x".repeat(MAX_EVENT_PAYLOAD)],
    };
    let size = check_event_size(&huge).expect("serialize oversized event");
    assert!(size > MAX_EVENT_PAYLOAD);
    assert_eq!(
        size,
        serialized_event_size(&huge).expect("serialized_event_size")
    );
}

// TC-UNIT-IPC-005: paramsVersion increases strictly monotonically per session,
// stays isolated across sessions, and matches emitted DevParamsChanged events.
#[test]
fn session_versions_are_strictly_monotonic_per_session() {
    let versions = SessionVersions::new();
    assert_eq!(versions.current("s1"), 0);
    assert_eq!(versions.current("s2"), 0);

    let mut prev = 0_u32;
    for expected in 1..=20 {
        let next = versions.next("s1");
        assert_eq!(next.params_version, expected);
        assert!(next.params_version > prev);
        assert_eq!(versions.current("s1"), expected);
        prev = next.params_version;
    }

    // Separate session starts independently at 1.
    let s2_ev = versions.next_params_changed("s2", ChangeSource::Preset);
    assert_eq!(s2_ev.session_id, "s2");
    assert_eq!(s2_ev.version, 1);
    assert_eq!(s2_ev.source, ChangeSource::Preset);
    assert_eq!(versions.current("s1"), 20);

    // Event helper advances s1 monotonically.
    let s1_ev = versions.next_params_changed("s1", ChangeSource::Undo);
    assert_eq!(s1_ev.version, 21);
    assert_eq!(s1_ev.source, ChangeSource::Undo);

    // Closing a session clears its state.
    versions.remove("s1");
    assert_eq!(versions.current("s1"), 0);
    assert_eq!(versions.current("s2"), 1);
}

// TC-UNIT-IPC-005: concurrent bumps on one session yield unique consecutive versions 1..=N.
#[test]
fn session_versions_concurrent_monotonicity() {
    let versions = Arc::new(SessionVersions::new());
    let mut handles = Vec::new();
    for _ in 0..4 {
        let v = Arc::clone(&versions);
        handles.push(thread::spawn(move || {
            (0..50)
                .map(|_| v.next("shared").params_version)
                .collect::<Vec<_>>()
        }));
    }

    let mut all = Vec::with_capacity(200);
    for h in handles {
        all.extend(h.join().expect("thread join"));
    }
    all.sort_unstable();
    let expected: Vec<u32> = (1..=200).collect();
    assert_eq!(all, expected);
    assert_eq!(versions.current("shared"), 200);
}

// CHG-0023: wire values of the degrade reasons added by CHG-0017/CHG-0018.
#[test]
fn degrade_reason_lut_missing_and_ai_unavailable_wire_values() {
    for (reason, wire) in [
        (DegradeReason::LutMissing, "lut_missing"),
        (DegradeReason::AiUnavailable, "ai_unavailable"),
    ] {
        assert_eq!(serde_json::to_value(reason).expect("serialize"), wire);
    }
}

// CHG-0048, TC-INT-PRF-001: DevDegraded.path carries JSON Pointer only (never an OS path),
// is omitted when None, and LutMissingGate emits once per (session, lutId).
#[test]
fn dev_degraded_path_contract_and_lut_missing_dedupe() {
    // Reject OS paths and unknown pointers.
    for bad in [
        "C:\\Users\\a\\look.cube",
        "/home/u/look.cube",
        "look/lut_id",
        "/look/other",
    ] {
        assert!(DevDegraded::lut_missing("s1", bad).is_none(), "{bad}");
    }

    // Wire round-trip: with path, without path, and old payload lacking path.
    let ev = DevDegraded::lut_missing("s1", LUT_ID_PTR).expect("valid pointer");
    let v = serde_json::to_value(&ev).expect("serialize");
    assert_eq!(v["sessionId"], "s1");
    assert_eq!(v["reason"], "lut_missing");
    assert_eq!(v["path"], "/look/lut_id");
    let old: DevDegraded =
        serde_json::from_value(serde_json::json!({"sessionId": "s1", "reason": "gpu_lost"}))
            .expect("old payload");
    assert_eq!(old.path, None);

    // Deduplication: once per (session, id); new id or new session emits again.
    let gate = LutMissingGate::new();
    let mut emitted = Vec::new();
    let look_with = |film_sim: Option<&str>, lut_id: Option<&str>| Look {
        film_sim: film_sim.map(str::to_owned),
        lut_id: lut_id.map(str::to_owned),
        ..Look::default()
    };
    for _ in 0..3 {
        let resolved = gate.resolve_and_emit(
            "s1",
            &look_with(None, Some("u_missing_1")),
            |_| None,
            |e| emitted.push(e),
        );
        assert!(resolved.is_identity());
    }
    assert_eq!(emitted.len(), 1);
    assert_eq!(emitted[0].path.as_deref(), Some(LUT_ID_PTR));

    // Different missing id in same session emits once; missing film_sim uses FILM_SIM_PTR.
    gate.resolve_and_emit(
        "s1",
        &look_with(Some("b_missing"), Some("u_missing_2")),
        |_| None,
        |e| emitted.push(e),
    );
    assert_eq!(emitted.len(), 3);
    assert_eq!(emitted[1].path.as_deref(), Some(FILM_SIM_PTR));
    assert_eq!(emitted[2].path.as_deref(), Some(LUT_ID_PTR));

    // Separate session with the same missing id emits once; closing resets the session.
    gate.resolve_and_emit(
        "s2",
        &look_with(None, Some("u_missing_1")),
        |_| None,
        |e| emitted.push(e),
    );
    assert_eq!(emitted.len(), 4);
    assert_eq!(emitted[3].session_id, "s2");

    gate.remove_session("s1");
    gate.resolve_and_emit(
        "s1",
        &look_with(None, Some("u_missing_1")),
        |_| None,
        |e| emitted.push(e),
    );
    assert_eq!(emitted.len(), 5);
}

// CHG-0059, CHG-0060: DevRenderState.outOfBounds is additive, omitted when false,
// defaults to false when absent on wire, and parses true when present.
#[test]
fn dev_render_state_out_of_bounds_contract() {
    let base = DevRenderState {
        session_id: "s1".to_owned(),
        state: RenderPhase::Idle,
        quality: RenderQuality::Settled,
        generation: 3,
        version: 4,
        ms: 12,
        out_of_bounds: false,
    };
    let wire_false = serde_json::to_value(&base).expect("serialize false");
    assert!(wire_false.get("outOfBounds").is_none());
    let parsed_old: DevRenderState = serde_json::from_value(wire_false).expect("parse old");
    assert!(!parsed_old.out_of_bounds);

    let oob = DevRenderState {
        out_of_bounds: true,
        ..base
    };
    let wire_true = serde_json::to_value(&oob).expect("serialize true");
    assert_eq!(wire_true["outOfBounds"], true);
    let parsed_true: DevRenderState = serde_json::from_value(wire_true).expect("parse true");
    assert!(parsed_true.out_of_bounds);
}
