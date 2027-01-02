//! SPEC-D03 T-D03-03: request, bucket, key selection and update decision.
#![allow(clippy::unwrap_used)]

use base64::{Engine, engine::general_purpose::STANDARD};
use literaw_app::update::check::{Context, build_request, decide_response};
use literaw_app::update::keys::{EMBEDDED, select_key};
use literaw_app::update::state::{load_or_create, save};
use literaw_app::update::{
    Channel, LicenseMajorLimit, ManifestProblem, NoLicenseLimit, SigLayer, UpdateFailure,
    UpdateSettings, UpdateState, install_bucket,
};
use literaw_core::settings::SettingsStore;
use serde_json::json;

const ORIGIN: &str = "https://dl.literaw.example";

struct Max(u32);
impl LicenseMajorLimit for Max {
    fn licensed_max_major(&self) -> Option<u32> {
        Some(self.0)
    }
}

/// Minisign `.pub` / `.sig` files as Tauri encodes them, with a chosen key id.
fn encoded(payload_len: usize, key_id: u8) -> String {
    let mut raw = b"Ed".to_vec();
    raw.extend([key_id; 8]);
    raw.resize(payload_len, 7);
    STANDARD.encode(format!(
        "untrusted comment: test\n{}\n",
        STANDARD.encode(raw)
    ))
}
fn pubkey(key_id: u8) -> String {
    encoded(42, key_id)
}
fn signature(key_id: u8) -> String {
    encoded(74, key_id)
}

fn manifest(version: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "version": version,
        "notes": "ghi chú",
        "notes_en": "notes",
        "pub_date": "2027-01-02T00:00:00Z",
        "platforms": { "windows-x86_64": {
            "signature": signature(1),
            "url": format!("{ORIGIN}/v{version}/LiteRAW-Studio_{version}_x64-setup.exe"),
            "size": 1000
        }}
    }))
    .unwrap()
}

struct Case {
    current: &'static str,
    settings: UpdateSettings,
    rolled_back_from: Option<&'static str>,
}

impl Case {
    fn new(current: &'static str, channel: Channel) -> Self {
        Self {
            current,
            settings: UpdateSettings {
                channel,
                ..UpdateSettings::default()
            },
            rolled_back_from: None,
        }
    }

    fn run(
        &self,
        status: u16,
        body: &[u8],
        limit: &dyn LicenseMajorLimit,
        locale: &str,
    ) -> Result<UpdateState, UpdateFailure> {
        decide_response(
            status,
            body,
            &Context {
                current_version: self.current,
                settings: &self.settings,
                rolled_back_from: self.rolled_back_from,
                limit,
                locale,
                download_origin: ORIGIN,
                checked_at: "now",
            },
        )
    }

    fn offer(&self, version: &str) -> UpdateState {
        self.run(200, &manifest(version), &NoLicenseLimit, "vi")
            .unwrap()
    }
}

fn up_to_date() -> UpdateState {
    UpdateState::UpToDate {
        checked_at: "now".into(),
    }
}

fn is_available(state: &UpdateState, want: &str) -> bool {
    matches!(state, UpdateState::Available { version, .. } if version == want)
}

// TC-UNIT-UPD-001
#[test]
fn semver_channel_skip_rollback_and_license_decide_the_state() {
    let mut c = Case::new("1.0.2", Channel::Stable);
    assert!(is_available(&c.offer("1.0.3"), "1.0.3"));
    assert!(is_available(&c.offer("1.0.10"), "1.0.10"));
    for old in ["1.0.2", "1.0.1", "0.9.0", "1.0.2-beta.9"] {
        assert_eq!(c.offer(old), up_to_date(), "{old}");
    }
    // Stable never takes a pre-release.
    assert_eq!(c.offer("1.1.0-beta.1"), up_to_date());
    c.settings.skipped_versions = vec!["1.0.3".into()];
    assert_eq!(c.offer("1.0.3"), up_to_date());
    assert!(is_available(&c.offer("1.0.4"), "1.0.4"));
    c.rolled_back_from = Some("1.0.4");
    assert_eq!(c.offer("1.0.4"), up_to_date());
    assert!(is_available(&c.offer("1.0.5"), "1.0.5"));

    let beta = Case::new("1.1.0-beta.2", Channel::Beta);
    assert!(is_available(&beta.offer("1.1.0-beta.10"), "1.1.0-beta.10"));
    assert!(is_available(&beta.offer("1.1.0"), "1.1.0"));
    // AC-D03-10: back on stable nothing older is offered, the release is.
    let back = Case::new("1.1.0-beta.2", Channel::Stable);
    assert_eq!(back.offer("1.0.3"), up_to_date());
    assert!(is_available(&back.offer("1.1.0"), "1.1.0"));

    let licensed = Case::new("1.5.0", Channel::Stable);
    assert_eq!(
        licensed.run(200, &manifest("2.0.0"), &Max(1), "vi"),
        Ok(UpdateState::NeedsLicenseUpgrade {
            version: "2.0.0".into()
        })
    );
    assert!(is_available(
        &licensed
            .run(200, &manifest("1.6.0"), &Max(1), "vi")
            .unwrap(),
        "1.6.0"
    ));
    assert!(is_available(&licensed.offer("2.0.0"), "2.0.0"));
}

// TC-UNIT-UPD-001
#[test]
fn responses_map_to_states_and_failures() {
    let c = Case::new("1.0.0", Channel::Stable);
    let run = |status, body: &[u8], locale| c.run(status, body, &NoLicenseLimit, locale);
    assert_eq!(run(204, b"", "vi"), Ok(up_to_date()));
    let notes = |body: &[u8], locale| match run(200, body, locale) {
        Ok(UpdateState::Available { notes, size, .. }) => {
            assert_eq!(size, Some(1000));
            notes
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(notes(&manifest("1.0.1"), "vi"), "ghi chú");
    assert_eq!(notes(&manifest("1.0.1"), "en"), "notes");
    let mut no_en: serde_json::Value = serde_json::from_slice(&manifest("1.0.1")).unwrap();
    no_en.as_object_mut().unwrap().remove("notes_en");
    assert_eq!(notes(&serde_json::to_vec(&no_en).unwrap(), "en"), "ghi chú");

    for status in [404, 500, 302] {
        assert!(matches!(
            run(status, b"", "vi"),
            Err(UpdateFailure::NetworkOff { .. })
        ));
    }

    let bad = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut v: serde_json::Value = serde_json::from_slice(&manifest("1.0.1")).unwrap();
        edit(&mut v);
        match run(200, &serde_json::to_vec(&v).unwrap(), "vi") {
            Err(UpdateFailure::Manifest { detail }) => detail,
            other => panic!("{other:?}"),
        }
    };
    let platform = |v: &mut serde_json::Value, key: &str, value: serde_json::Value| {
        v["platforms"]["windows-x86_64"][key] = value;
    };
    assert_eq!(bad(&|v| v["extra"] = json!(1)), ManifestProblem::Schema);
    assert_eq!(
        bad(&|v| v["version"] = json!("1.0")),
        ManifestProblem::Schema
    );
    assert_eq!(
        bad(&|v| v["version"] = json!("1.0.1+build")),
        ManifestProblem::Schema
    );
    assert_eq!(
        bad(&|v| platform(v, "signature", json!(null))),
        ManifestProblem::Schema
    );
    assert_eq!(
        bad(&|v| platform(v, "url", json!("https://dl.literaw.example.evil/x.exe"))),
        ManifestProblem::ForeignUrl
    );
    assert_eq!(
        bad(&|v| platform(v, "size", json!(167_772_161))),
        ManifestProblem::Size
    );
    assert_eq!(
        bad(&|v| v["notes"] = json!("x".repeat(4001))),
        ManifestProblem::Schema
    );
}

// TC-UNIT-UPD-001
#[test]
fn settings_are_read_from_the_store_and_a_bad_field_fails_closed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = SettingsStore::load(&path);
    assert_eq!(
        UpdateSettings::from_store(&store),
        UpdateSettings::default()
    );
    store
        .apply_patch(&json!({"updates": {
            "auto_check": false, "channel": "beta", "skipped_versions": ["1.0.3"]
        }}))
        .unwrap();
    assert_eq!(
        UpdateSettings::from_store(&store),
        UpdateSettings {
            auto_check: false,
            channel: Channel::Beta,
            skipped_versions: vec!["1.0.3".into()],
        }
    );
    // A bad channel must not turn the network back on, and a bad switch means off.
    store
        .apply_patch(&json!({"updates": {"channel": "nightly"}}))
        .unwrap();
    let s = UpdateSettings::from_store(&store);
    assert!(!s.auto_check);
    assert_eq!(s.channel, Channel::Stable);
    store
        .apply_patch(&json!({"updates": {"auto_check": "yes"}}))
        .unwrap();
    assert!(!UpdateSettings::from_store(&store).auto_check);
}

// TC-UNIT-UPD-005
#[test]
fn bucket_follows_the_formula_and_is_uniform() {
    let uuid = "00000000-0000-4000-8000-000000000000";
    let digest = blake3::hash(format!("literaw-bucket-v1{uuid}").as_bytes());
    let b = digest.as_bytes();
    assert_eq!(
        u16::from(install_bucket(uuid)),
        (u16::from(b[0]) + 256 * u16::from(b[1])) % 100
    );

    // Fixed ids keep the test deterministic.
    let mut counts = [0u32; 100];
    for i in 0..10_000u32 {
        let h = blake3::hash(&i.to_le_bytes());
        let mut bytes = [0; 16];
        bytes.copy_from_slice(&h.as_bytes()[..16]);
        let id = uuid::Builder::from_random_bytes(bytes)
            .into_uuid()
            .to_string();
        counts[usize::from(install_bucket(&id))] += 1;
    }
    let chi2: f64 = counts
        .iter()
        .map(|&n| (f64::from(n) - 100.0).powi(2) / 100.0)
        .sum();
    // 99 degrees of freedom, p = 0.01.
    assert!(chi2 < 134.64, "chi2 = {chi2}");
}

// TC-UNIT-UPD-005
#[test]
fn request_carries_the_bucket_and_no_identifier() {
    let dir = tempfile::tempdir().unwrap();
    let state = load_or_create(dir.path()).unwrap();
    let bucket = install_bucket(&state.install_uuid);
    let req = build_request(
        "https://updates.literaw.example",
        Channel::Beta,
        "1.2.3",
        bucket,
    );
    assert_eq!(
        req.url,
        "https://updates.literaw.example/v1/beta/windows-x86_64/1.2.3"
    );
    assert_eq!(
        req.headers,
        [
            ("User-Agent", "LiteRAW/1.2.3".to_string()),
            ("X-Install-Bucket", bucket.to_string()),
            ("Accept", "application/json".to_string()),
        ]
    );
    assert!(!format!("{req:?}").contains(&state.install_uuid));
}

// TC-UNIT-UPD-005
#[test]
fn install_uuid_is_local_stable_and_absent_from_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = load_or_create(dir.path()).unwrap();
    let id = uuid::Uuid::parse_str(&state.install_uuid).unwrap();
    assert_eq!(id.get_version_num(), 4);
    assert!(dir.path().join("updates/state.json").is_file());

    state.rolled_back_from = Some("1.0.4".into());
    save(dir.path(), &state).unwrap();
    assert_eq!(load_or_create(dir.path()).unwrap(), state);

    let settings_path = dir.path().join("settings.json");
    let store = SettingsStore::load(&settings_path);
    store
        .apply_patch(&json!({"updates": {"auto_check": false}}))
        .unwrap();
    let over_ipc = serde_json::to_string(&store.get()).unwrap();
    assert!(!over_ipc.contains(&state.install_uuid));
    assert!(
        !std::fs::read_to_string(settings_path)
            .unwrap()
            .contains(&state.install_uuid)
    );
}

// TC-UNIT-UPD-005
#[test]
fn damaged_state_is_replaced_but_an_unreadable_one_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("updates/state.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    for damaged in ["{", r#"{"install_uuid":"not-a-uuid"}"#] {
        std::fs::write(&file, damaged).unwrap();
        let state = load_or_create(dir.path()).unwrap();
        assert!(uuid::Uuid::parse_str(&state.install_uuid).is_ok());
        assert_eq!(load_or_create(dir.path()).unwrap(), state);
    }
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(load_or_create(dir.path()).is_err());
}

// TC-UNIT-UPD-006
#[test]
fn key_is_chosen_by_signature_key_id() {
    let current = pubkey(1);
    let next = pubkey(2);
    let keys = [current.as_str(), next.as_str()];
    assert_eq!(select_key(&signature(1), &keys), Ok(current.as_str()));
    assert_eq!(select_key(&signature(2), &keys), Ok(next.as_str()));
    let unknown = Err(UpdateFailure::Signature {
        layer: SigLayer::UnknownKey,
    });
    assert_eq!(select_key(&signature(3), &keys), unknown);
    // No key ships yet: everything is unknown.
    assert_eq!(select_key(&signature(1), EMBEDDED), unknown);
    // Only the current and the next key are ever trusted.
    let third = pubkey(3);
    let three = [current.as_str(), next.as_str(), third.as_str()];
    assert_eq!(select_key(&signature(3), &three), unknown);

    for garbage in ["", "!!!", &STANDARD.encode("one line"), &pubkey(1)] {
        assert_eq!(
            select_key(garbage, &keys),
            Err(UpdateFailure::Signature {
                layer: SigLayer::Minisign
            }),
            "{garbage}"
        );
    }
}
