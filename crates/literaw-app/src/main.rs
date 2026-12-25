//! LiteRAW Studio — Tauri 2 host.
// Prevents an extra console window on Windows in release; DO NOT REMOVE.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use literaw_ai::registry::Policy;
use literaw_app::develop::color_sample_commands::SampleFrames;
use literaw_app::export::estimate::EstimateSamples;
use literaw_app::ipc::ai::{AiConfig, AiState};
use literaw_app::ipc::jobs::JobRegistry;
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::Library;
use literaw_app::net::models::MODELS_HOST;
use literaw_app::session::lens_db::LensDbHandle;
use literaw_app::shell::open_paths::PendingPaths;
use literaw_app::shell::single_instance;
use literaw_core::graph::{CacheBudget, MemoryNodeCache};
use literaw_core::memory::{AtomicLedger, MachineInfo, compute_budget};
use literaw_core::pyramid::level::GpuTier;
use literaw_core::settings::SettingsStore;
use literaw_io::sidecar::SidecarWriter;
use tauri::{Manager, RunEvent};

use literaw_telemetry::crash::{
    MonitorMode, parse_monitor_arg, resolve_crash_dir, run_crash_monitor,
};
use literaw_telemetry::init::{LogOptions, init_logging, resolve_logs_dir};
use literaw_telemetry::redact::Redactor;
use literaw_telemetry::writer::SystemClock;

/// Total budget for flushing sidecars on exit (REQ-P13-12).
const SIDECAR_EXIT_FLUSH: Duration = Duration::from_secs(1);

fn init_preset_library(
    app: &tauri::App,
    user_data: &std::path::Path,
) -> tauri::Result<Arc<literaw_preset::PresetLibrary>> {
    // REQ-L01-17: system/user/pack preset directories scanned on a background thread.
    Ok(Arc::new(literaw_preset::PresetLibrary::open_background(
        literaw_preset::LibraryDirs {
            system_dir: app.path().resource_dir()?.join("presets"),
            user_dir: user_data.join("presets/user"),
            packs_dir: user_data.join("presets/packs"),
        },
    )))
}

fn main() {
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    // Run the crash monitor before logging or Tauri start to keep its RSS minimal (REQ-F06-08).
    match parse_monitor_arg(std::env::args_os().skip(1)) {
        MonitorMode::Monitor(socket) => {
            let crash_dir = resolve_crash_dir(local_app_data.as_deref());
            std::process::exit(run_crash_monitor(&socket, &crash_dir));
        }
        MonitorMode::MissingSocket => {
            eprintln!("--crash-monitor requires a socket argument");
            std::process::exit(2);
        }
        MonitorMode::Normal => {}
    }

    // Load settings before logging starts so `paths.logs_dir` can configure the log directory
    // (REQ-U09-01, REQ-F06-19).
    let settings_path = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| local_app_data.clone())
        .unwrap_or_else(std::env::temp_dir)
        .join("LiteRAW")
        .join("settings.json");
    let settings_store = Arc::new(SettingsStore::load(settings_path));
    let configured_logs_dir = settings_store.get().paths.logs_dir.map(PathBuf::from);

    // shortcut: zero salt until per-install salt storage lands.
    let _log = init_logging(LogOptions {
        logs_dir: resolve_logs_dir(configured_logs_dir.as_deref(), local_app_data.as_deref()),
        directive: std::env::var("LITERAW_LOG").ok(),
        console: cfg!(debug_assertions),
        clock: Arc::new(SystemClock),
        redactor: Redactor::new([0; 16], std::env::var("USERNAME").ok()),
    })
    .inspect_err(|err| eprintln!("logging disabled: {err}"))
    .ok();
    settings_store.log_load_report();

    // One writer per process (REQ-P13-13); sessions reach it through Tauri state.
    let writer = Arc::new(SidecarWriter::start());
    let builder = literaw_app::ipc::builder();
    let invoke_handler = builder.invoke_handler();
    // shortcut: no wgpu adapter yet, so the lowest tier; no image open, so 24 MP and 2 sessions.
    let budget = compute_budget(&MachineInfo::detect(0, 0, false, GpuTier::C), 24.0, 2);
    let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
        gpu_bytes: budget.vram_preview,
        cpu_bytes: budget.node_cache_cpu,
    }));
    let ledger = Arc::new(AtomicLedger::new(&budget, cache));
    let app = match tauri::Builder::default()
        .plugin(single_instance::plugin())
        .plugin(tauri_plugin_dialog::init())
        .manage(PendingPaths::default())
        .manage(settings_store)
        .manage(writer.clone())
        .manage(SessionRegistry::default())
        .manage(SampleFrames::default())
        .manage(EstimateSamples::default())
        .manage(ledger)
        .setup(move |app| {
            builder.mount_events(app)?;
            // REQ-U02-07: `%LOCALAPPDATA%/LiteRAW/cache/index.db`.
            let cache_dir = local_app_data
                .clone()
                .unwrap_or_else(std::env::temp_dir)
                .join("LiteRAW/cache");
            let sink = Arc::new(app.handle().clone());
            app.manage(Library::open(cache_dir.join("index.db"), sink)?);
            app.manage(JobRegistry::new(app.handle().clone()));
            // REQ-P10-01: shipped lensfun data, then `%APPDATA%/LiteRAW/lensfun-db`.
            let user_data = match std::env::var_os("APPDATA") {
                Some(dir) => PathBuf::from(dir).join("LiteRAW"),
                None => app.path().app_data_dir()?,
            };
            app.manage(LensDbHandle::start(vec![
                app.path().resource_dir()?.join("lensfun"),
                user_data.join("lensfun-db"),
            ]));
            app.manage(init_preset_library(app, &user_data)?);
            let data_dir = match &local_app_data {
                Some(dir) => dir.join("LiteRAW"),
                None => app.path().app_local_data_dir()?,
            };
            let ai = AiConfig {
                data_dir,
                bundled_dir: app.path().resource_dir()?.join("resources/models"),
                policy: Policy::production(),
                base_url: format!("https://{MODELS_HOST}"),
                backoff: [1, 2, 4].map(Duration::from_secs),
            };
            app.manage(Arc::new(AiState::new(ai, Arc::new(app.handle().clone()))?));
            single_instance::start(app.handle());
            Ok(())
        })
        .invoke_handler(invoke_handler)
        .build(tauri::generate_context!())
    {
        Ok(app) => app,
        Err(err) => {
            eprintln!("LiteRAW Studio failed to start: {err}");
            std::process::exit(1);
        }
    };
    app.run(move |_, event| {
        // Flush every unsaved sidecar before the process exits (REQ-P13-12).
        if let RunEvent::ExitRequested { .. } = event {
            for (_, res) in writer.flush_all(SIDECAR_EXIT_FLUSH) {
                if let Err(err) = res {
                    tracing::error!(error = %err, "sidecar flush on exit failed");
                }
            }
        }
    });
}
