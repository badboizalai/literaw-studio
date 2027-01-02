//! SPEC-M02 T-M02-03: license gate decision table, lock parsing, `AiError` codes.

#![allow(clippy::unwrap_used)]

use literaw_core::ai::{
    AiError, BuildProfile, Date, GateDecision, GateReason, LockEntry, ModelLock, Verdict,
    license_gate,
};
use proptest::prelude::*;
use serde_json::{Value, json};

const EXAMPLE: &str = include_str!(
    "../../../specs/features/SPEC-M02-ai-runtime-model-registry/contracts/models.lock.m02.example.json"
);
const V1_LOCK: &str = include_str!("fixtures/models.lock.v1.json");
const REPO_LOCK: &str = include_str!("../../../models/models.lock.json");
const CODES: &str =
    include_str!("../../../specs/features/SPEC-F04-typed-ipc/contracts/error-codes.json");
const VI: &str = include_str!("../../../locales/vi.json");
const EN: &str = include_str!("../../../locales/en.json");

/// The M02 example lock with its placeholder hashes made valid.
fn example() -> Value {
    serde_json::from_str(&EXAMPLE.replace("TODO-placeholder", &"ab".repeat(32))).unwrap()
}

fn parse(v: &Value) -> Result<ModelLock, AiError> {
    ModelLock::parse(v.to_string().as_bytes())
}

fn entry() -> LockEntry {
    parse(&example()).unwrap().models.remove(0)
}

fn date(s: &str) -> Date {
    s.parse().unwrap()
}

// TC-UNIT-AIRT-001
#[derive(Debug, Clone, Copy)]
enum Approval {
    None,
    NoExpiry,
    Expires(i8),
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    // TC-UNIT-AIRT-001
    #[test]
    fn gate_decision_table(
        verdict in prop_oneof![Just(Verdict::Green), Just(Verdict::Yellow), Just(Verdict::Red)],
        ship in any::<bool>(),
        dev_only in any::<bool>(),
        approval in prop_oneof![
            Just(Approval::None),
            Just(Approval::NoExpiry),
            (-1i8..=1).prop_map(Approval::Expires),
        ],
        revoked in any::<bool>(),
        release in any::<bool>(),
        feature in any::<bool>(),
        // 0..3 = that license is absent, 3..6 = its evidence is empty, 6 = all present
        broken_license in prop_oneof![Just(6u8), 0u8..6],
    ) {
        let today = date("2026-12-22");
        let mut e = entry();
        e.verdict = verdict;
        e.ship = ship;
        e.dev_only = dev_only;
        e.revoked = revoked;
        e.approval = match approval {
            Approval::None => None,
            other => {
                let mut a = json!({"by": "Legal", "on": "2026-01-01", "ref": "ADR-x"});
                if let Approval::Expires(d) = other {
                    a["expires"] = json!(format!("2026-12-{}", 22 + i32::from(d)));
                }
                Some(serde_json::from_value(a).unwrap())
            }
        };
        let l = &mut e.licenses;
        match broken_license {
            0 => l.code = None,
            1 => l.weights = None,
            2 => l.dataset = None,
            3 => l.code.as_mut().unwrap().evidence.clear(),
            4 => l.weights.as_mut().unwrap().evidence.clear(),
            5 => l.dataset.as_mut().unwrap().evidence.clear(),
            _ => {}
        }
        let profile = if release { BuildProfile::Release } else { BuildProfile::Dev };

        let expected = if release && dev_only {
            Some(GateReason::DevOnlyInRelease)
        } else if revoked {
            Some(GateReason::Revoked)
        } else if broken_license < 6 {
            Some(GateReason::MissingLicense)
        } else if verdict == Verdict::Red {
            Some(GateReason::Red)
        } else if verdict == Verdict::Yellow && matches!(approval, Approval::None) {
            Some(GateReason::YellowUnapproved)
        } else if verdict == Verdict::Yellow && matches!(approval, Approval::Expires(-1)) {
            Some(GateReason::ApprovalExpired)
        } else if (dev_only && !feature) || (!dev_only && !ship) {
            Some(GateReason::NotShipped)
        } else {
            None
        };
        let expected = expected.map_or(GateDecision::Allowed, GateDecision::Denied);
        prop_assert_eq!(license_gate(&e, profile, feature, today), expected);
    }
}

// TC-UNIT-AIRT-001
#[test]
fn parses_v2_example_and_v1_dev_lock() {
    let lock = parse(&example()).unwrap();
    assert_eq!((lock.schema_version, lock.lock_seq), (2, Some(1)));
    assert_eq!(lock.models[0].files[0].sha256, [0xab; 32]);
    assert_eq!(lock.blocklist.len(), 1);

    let v1 = ModelLock::parse(V1_LOCK.as_bytes()).unwrap();
    assert_eq!((v1.schema_version, v1.lock_seq), (1, None));

    let repo = ModelLock::parse(REPO_LOCK.as_bytes()).unwrap();
    assert_eq!((repo.schema_version, repo.lock_seq), (2, Some(1)));
}

type Mutation = fn(&mut Value);

// TC-UNIT-AIRT-001
#[test]
fn rejects_invalid_locks() {
    let cases: [(&str, Mutation); 9] = [
        ("unknown root field", |v| v["extra"] = json!(1)),
        ("unknown entry field", |v| {
            v["models"][0]["shipp"] = json!(true);
        }),
        ("unknown file field", |v| {
            v["models"][0]["files"][0]["url"] = json!("x");
        }),
        ("schema_version 3", |v| v["schema_version"] = json!(3)),
        ("v2 without lock_seq", |v| {
            v.as_object_mut().unwrap().remove("lock_seq");
        }),
        ("lock_seq 0", |v| v["lock_seq"] = json!(0)),
        ("uppercase sha256", |v| {
            v["models"][0]["files"][0]["sha256"] = json!("AB".repeat(32));
        }),
        ("short sha256", |v| {
            v["models"][0]["files"][0]["sha256"] = json!("ab");
        }),
        ("bad expiry date", |v| {
            v["models"][0]["approval"] =
                json!({"by": "L", "on": "2026-01-01", "ref": "r", "expires": "2026-13-01"});
        }),
    ];
    for (name, mutate) in cases {
        let mut v = example();
        mutate(&mut v);
        assert!(parse(&v).is_err(), "{name} must be rejected");
    }
}

// TC-UNIT-AIRT-004
#[test]
fn every_error_maps_to_a_known_code_with_vi_and_en_text() {
    let id = || "m".to_owned();
    let mut errors = vec![
        AiError::ModelRequired {
            model_id: id(),
            size_bytes: 1,
        },
        AiError::Integrity { model_id: id() },
        AiError::Download { reason: id() },
        AiError::Offline,
        AiError::ProviderUnavailable(id()),
        AiError::Vram,
        AiError::UnsupportedOp(id()),
        AiError::NonFinite,
        AiError::Cancelled,
        AiError::Panic,
        AiError::Runtime(id()),
        AiError::Lock(id()),
    ];
    errors.extend(
        [
            GateReason::MissingLicense,
            GateReason::Red,
            GateReason::YellowUnapproved,
            GateReason::ApprovalExpired,
            GateReason::DevOnlyInRelease,
            GateReason::NotShipped,
            GateReason::Revoked,
        ]
        .map(AiError::Gate),
    );

    let codes: Value = serde_json::from_str(CODES).unwrap();
    let locales: [Value; 2] = [VI, EN].map(|s| serde_json::from_str(s).unwrap());
    for err in errors {
        let row = codes["codes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["code"] == err.code())
            .unwrap_or_else(|| panic!("{err:?}: {} not in error-codes.json", err.code()));
        let pointer = format!("/{}", row["messageKey"].as_str().unwrap().replace('.', "/"));
        for locale in &locales {
            let flat = &locale[row["messageKey"].as_str().unwrap()];
            assert!(
                flat.is_string() || locale.pointer(&pointer).is_some(),
                "{err:?}: {pointer} missing in a locale"
            );
        }
        assert_eq!(
            err.reason().is_some(),
            err.code() == "E_AI_FAILED" || err.code() == "E_MODEL_DOWNLOAD"
        );
    }
    assert_eq!(AiError::Gate(GateReason::Revoked).reason(), Some("revoked"));
    assert_eq!(
        AiError::Gate(GateReason::Red).reason(),
        Some("license_gate")
    );
}

// TC-INT-PARSE-001 (gate part): face models and the segmenter ship with an approval that expires.
#[test]
fn approved_face_entries_ship_until_their_approval_expires() {
    let lock = ModelLock::parse(REPO_LOCK.as_bytes()).unwrap();
    let gate = |e: &LockEntry, day| license_gate(e, BuildProfile::Release, false, date(day));
    for id in [
        "mediapipe-face-detector-short",
        "mediapipe-face-landmarks-478",
        "mediapipe-selfie-segmenter",
    ] {
        let mut e = lock.models.iter().find(|m| m.id == id).unwrap().clone();
        let approval = e.approval.clone().unwrap();
        // CHG-0116: an owner decision, never recorded as a legal review.
        assert_eq!(approval.by, "Chủ dự án (ủy quyền cho phiên chính)", "{id}");
        let record = format!(
            "{}/../../{}",
            env!("CARGO_MANIFEST_DIR"),
            approval.reference
        );
        assert!(std::path::Path::new(&record).is_file(), "{id}: {record}");
        assert_eq!(gate(&e, "2027-07-02"), GateDecision::Allowed, "{id}");
        assert_eq!(
            gate(&e, "2027-07-03"),
            GateDecision::Denied(GateReason::ApprovalExpired),
            "{id}"
        );
        e.approval = None;
        assert_eq!(
            gate(&e, "2027-01-02"),
            GateDecision::Denied(GateReason::YellowUnapproved),
            "{id}: ship without approval"
        );
    }
}

// TC-INT-PARSE-001 (gate part): Multiclass stays out of release until approved.
#[test]
fn multiclass_is_gated_until_approved() {
    let lock = ModelLock::parse(REPO_LOCK.as_bytes()).unwrap();
    let today = date("2027-01-02");
    let gate = |e: &LockEntry| license_gate(e, BuildProfile::Release, false, today);
    let id = "mediapipe-selfie-multiclass-256";
    let mut e = lock.models.iter().find(|m| m.id == id).unwrap().clone();
    assert!(!e.ship && !e.dev_only && e.approval.is_none());
    for ship in [false, true] {
        e.ship = ship;
        assert_eq!(
            gate(&e),
            GateDecision::Denied(GateReason::YellowUnapproved),
            "ship {ship} without approval"
        );
    }
    e.approval = Some(
        serde_json::from_value(json!({"by": "test", "on": "2027-01-02", "ref": "test"})).unwrap(),
    );
    assert_eq!(gate(&e), GateDecision::Allowed);
}
