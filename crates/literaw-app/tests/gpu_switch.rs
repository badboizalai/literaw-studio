//! SPEC-U09 §3 startup recovery for an interrupted or unstable GPU switch.
#![allow(clippy::unwrap_used)]

use literaw_app::gpu_switch::{StartupRecovery, finish_startup, prepare_startup};
use literaw_core::settings::{GpuBackend, GpuSettings, PendingSwitch, SettingsStore};
use tempfile::TempDir;

const ADAPTER: &str = "8086:1234:0";

fn switched_settings(dir: &TempDir, committed: bool) -> SettingsStore {
    let store = SettingsStore::load(dir.path().join("settings.json"));
    store
        .update_internal(|settings| {
            settings.gpu.adapter = ADAPTER.into();
            settings.gpu.backend = if committed {
                GpuBackend::Vulkan
            } else {
                GpuBackend::Dx12
            };
            settings.gpu.pending_switch = Some(PendingSwitch {
                at_unix: 1,
                prev_adapter: ADAPTER.into(),
                prev_backend: GpuBackend::Dx12,
                failed_starts: 0,
            });
        })
        .unwrap();
    store
}

// TC-INT-SET-005
#[test]
fn third_launch_after_two_failed_starts_restores_auto_dx12() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.json");
    switched_settings(&dir, true);

    for expected in 1..=2 {
        let store = SettingsStore::load(&path);
        let StartupRecovery::Watching(pending) = prepare_startup(&store).unwrap() else {
            panic!("the first two attempts must continue with the selected GPU");
        };
        assert_eq!(pending.failed_starts, expected);
        let gpu = SettingsStore::load(&path).get().gpu;
        assert_eq!(gpu.adapter, ADAPTER);
        assert_eq!(gpu.backend, GpuBackend::Vulkan);
        assert_eq!(gpu.pending_switch, Some(pending));
        // Dropping the process's store without finishing simulates an early crash.
    }

    assert_eq!(
        prepare_startup(&SettingsStore::load(&path)).unwrap(),
        StartupRecovery::Reverted
    );
    let store = SettingsStore::load(&path);
    assert_eq!(store.get().gpu, GpuSettings::default());
    assert_eq!(prepare_startup(&store).unwrap(), StartupRecovery::Idle);
}

// TC-INT-SET-005
#[test]
fn interrupted_switch_keeps_the_previous_selection() {
    let dir = TempDir::new().unwrap();
    let store = switched_settings(&dir, false);
    assert_eq!(prepare_startup(&store).unwrap(), StartupRecovery::Idle);
    let gpu = SettingsStore::load(dir.path().join("settings.json"))
        .get()
        .gpu;
    assert_eq!(gpu.adapter, ADAPTER);
    assert_eq!(gpu.backend, GpuBackend::Dx12);
    assert_eq!(gpu.pending_switch, None);
}

// TC-INT-SET-005
#[test]
fn completed_startup_clears_the_marker_but_leaves_a_later_switch_alone() {
    let dir = TempDir::new().unwrap();
    let store = switched_settings(&dir, true);
    let StartupRecovery::Watching(pending) = prepare_startup(&store).unwrap() else {
        panic!("startup must track the saved switch");
    };
    finish_startup(&store, &pending).unwrap();

    let path = dir.path().join("settings.json");
    let gpu = SettingsStore::load(&path).get().gpu;
    assert_eq!(gpu.backend, GpuBackend::Vulkan);
    assert_eq!(gpu.pending_switch, None);

    let replacement = PendingSwitch {
        at_unix: pending.at_unix,
        prev_adapter: ADAPTER.into(),
        prev_backend: GpuBackend::Vulkan,
        failed_starts: 0,
    };
    store
        .update_internal(|settings| settings.gpu.pending_switch = Some(replacement.clone()))
        .unwrap();
    finish_startup(&store, &pending).unwrap();
    assert_eq!(
        SettingsStore::load(&path).get().gpu.pending_switch,
        Some(replacement)
    );
}
