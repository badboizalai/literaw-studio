//! Startup recovery for GPU switches (SPEC-U09, `ipc-settings.md` §3).

use std::sync::Arc;
use std::time::Duration;

use literaw_core::settings::{GpuSettings, PendingSwitch, SettingsStore, StoreError};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, RunEvent, Wry};

const STABLE_STARTUP: Duration = Duration::from_mins(1);

#[derive(Debug, PartialEq, Eq)]
pub enum StartupRecovery {
    Idle,
    Watching(PendingSwitch),
    Reverted,
}

/// Records the launch before GPU initialization, or reverts after two failed starts.
///
/// # Errors
/// Returns a settings error if the recovery decision could not be saved.
pub fn prepare_startup(store: &SettingsStore) -> Result<StartupRecovery, StoreError> {
    if store.get().gpu.pending_switch.is_none() {
        return Ok(StartupRecovery::Idle);
    }

    let mut recovery = StartupRecovery::Idle;
    store.update_internal(|settings| {
        let gpu = &mut settings.gpu;
        let Some(pending) = &mut gpu.pending_switch else {
            return;
        };
        if gpu.adapter == pending.prev_adapter && gpu.backend == pending.prev_backend {
            gpu.pending_switch = None;
        } else if pending.failed_starts >= 2 {
            *gpu = GpuSettings::default();
            recovery = StartupRecovery::Reverted;
        } else {
            pending.failed_starts += 1;
            recovery = StartupRecovery::Watching(pending.clone());
        }
    })?;
    Ok(recovery)
}

/// Clears the launch's marker after 60 seconds or a clean exit.
///
/// # Errors
/// Returns a settings error if clearing the marker could not be saved.
pub fn finish_startup(store: &SettingsStore, pending: &PendingSwitch) -> Result<(), StoreError> {
    store.update_internal(|settings| {
        if settings.gpu.pending_switch.as_ref() == Some(pending) {
            settings.gpu.pending_switch = None;
        }
    })?;
    Ok(())
}

/// Install after the single-instance plugin, before the renderer is initialized.
#[must_use]
pub fn startup_plugin() -> TauriPlugin<Wry> {
    Builder::<_, ()>::new("gpu-startup")
        .setup(|app, _| {
            let store = app.state::<Arc<SettingsStore>>();
            let recovery = prepare_startup(&store).unwrap_or_else(|err| {
                tracing::warn!(error = %err, "GPU startup recovery could not be saved");
                StartupRecovery::Idle
            });
            if recovery == StartupRecovery::Reverted {
                tracing::warn!("restored automatic DX12 selection after two failed starts");
            }
            app.manage(recovery);
            Ok(())
        })
        .on_event(|app, event| {
            if !matches!(event, RunEvent::Ready | RunEvent::Exit) {
                return;
            }
            let StartupRecovery::Watching(pending) = app.state::<StartupRecovery>().inner() else {
                return;
            };
            let store = Arc::clone(app.state::<Arc<SettingsStore>>().inner());
            let pending = pending.clone();
            let finish = move || {
                if let Err(err) = finish_startup(&store, &pending) {
                    tracing::warn!(error = %err, "GPU startup marker could not be cleared");
                }
            };
            if matches!(event, RunEvent::Ready) {
                if let Err(err) = std::thread::Builder::new()
                    .name("gpu-startup".into())
                    .spawn(move || {
                        std::thread::sleep(STABLE_STARTUP);
                        finish();
                    })
                {
                    tracing::warn!(error = %err, "GPU startup timer could not start");
                }
            } else {
                finish();
            }
        })
        .build()
}
