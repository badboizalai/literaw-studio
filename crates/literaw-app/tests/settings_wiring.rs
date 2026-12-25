//! Settings wired into the places that used constants (SPEC-U09 T-U09-16): TC-INT-SET-006.

// Test code: a failed `expect` is a test failure.
#![allow(clippy::expect_used)]

use literaw_ai::registry::Policy;
use literaw_ai::runtime::{BuildProfile, Date};
use literaw_app::ipc::ai::{AiConfig, AiEvent, AiEventSink, AiState};
use literaw_app::session::open::{history_persist, set_history_persist};
use literaw_core::settings::Settings;
use std::sync::Arc;
use std::time::Duration;

struct Quiet;

impl AiEventSink for Quiet {
    fn emit(&self, _event: AiEvent) {}
}

fn state(name: &str) -> (AiState, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("literaw-wiring-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let lock = serde_json::to_vec(&serde_json::json!({
        "schema_version": 1, "generated_by": "test", "models": []
    }))
    .expect("lock");
    let config = AiConfig {
        data_dir: dir.clone(),
        bundled_dir: dir.join("bundled"),
        policy: Policy {
            profile: BuildProfile::Release,
            dev_models: false,
            app_version: "0.1.0".to_owned(),
            bundled_lock: lock,
            pubkeys: Vec::new(),
            today: "2026-12-23".parse::<Date>().expect("date"),
        },
        base_url: "https://example.invalid".to_owned(),
        backoff: [Duration::from_millis(1); 3],
    };
    (AiState::new(config, Arc::new(Quiet)).expect("state"), dir)
}

// TC-INT-SET-006: `cache.ai_max_mb` and `privacy.air_gapped` apply without a restart.
#[test]
fn ai_settings_apply_hot() {
    let (ai, dir) = state("ai");
    assert_eq!(ai.cache_max_bytes(), 2048 << 20);
    assert!(!ai.is_air_gapped());

    let mut settings = Settings::default();
    settings.cache.ai_max_mb = 512;
    settings.privacy.air_gapped = true;
    ai.apply_settings(&settings);
    assert_eq!(ai.cache_max_bytes(), 512 << 20);
    assert!(ai.is_air_gapped());

    settings.privacy.air_gapped = false;
    ai.apply_settings(&settings);
    assert!(!ai.is_air_gapped());
    let _ = std::fs::remove_dir_all(dir);
}

// TC-INT-SET-006: `sidecar.history_persist` applies to the next autosave, capped at the max.
#[test]
fn history_persist_applies_hot_and_is_capped() {
    assert_eq!(history_persist(), 50);
    set_history_persist(0);
    assert_eq!(history_persist(), 0);
    set_history_persist(10_000);
    assert_eq!(history_persist(), 200);
    set_history_persist(50);
    assert_eq!(history_persist(), 50);
}
