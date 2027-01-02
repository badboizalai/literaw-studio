//! LiteRAW Studio — Tauri 2 host.
// Prevents an extra console window on Windows in release; DO NOT REMOVE.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use literaw_ai::registry::Policy;
use literaw_app::commands::batch::BatchState;
use literaw_app::commands::diagnostics::notify_crash_pending;
use literaw_app::export::develop::mount_export;
use literaw_app::export::estimate::EstimateSamples;
use literaw_app::export::job::ExportRunner;
use literaw_app::gpu_switch::GpuSwitchState;
use literaw_app::ipc::ai::{AiConfig, AiState};
use literaw_app::ipc::jobs::JobRegistry;
use literaw_app::ipc::retouch_faces::retouch_analysis_store;
use literaw_app::ipc::retouch_guardrails::emit_sink;
use literaw_app::ipc::storage::{MovableDir, StorageState};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::Library;
use literaw_app::library::prefetch::{Prefetcher, PreviewCache, preview_capacity};
use literaw_app::library::thumb_source::{DecoderProcessConfig, ProcessThumbSource};
use literaw_app::library::thumbs::{ThumbServiceConfig, ThumbnailService};
use literaw_app::net::models::MODELS_HOST;
use literaw_app::paths::AppPaths;
use literaw_app::preset::thumb::PresetThumbs;
use literaw_app::preset::xmp_commands::XmpBatchResults;
use literaw_app::profiles::commands::ProfilesDir;
use literaw_app::session::frames::mount_preview;
use literaw_app::session::lens_db::LensDbHandle;
use literaw_app::session::open::set_history_persist;
use literaw_app::session::scene_masks::mount_scene_masks;
use literaw_app::shell::open_paths::PendingPaths;
use literaw_app::shell::single_instance;
use literaw_app::webview_check;
use literaw_core::exec::threads::CpuPool;
use literaw_core::graph::{CacheBudget, MemoryNodeCache};
use literaw_core::memory::{AtomicLedger, MachineInfo, compute_budget};
use literaw_core::pyramid::level::GpuTier;
use literaw_core::settings::{Settings, SettingsStore};
use literaw_io::sidecar::SidecarWriter;
use tauri::{Manager, RunEvent, WebviewWindowBuilder};

use literaw_telemetry::crash::{
    CrashLedger, MonitorMode, attach_crash_handler, parse_monitor_arg, run_crash_monitor,
};
use literaw_telemetry::init::{LogOptions, init_logging};
use literaw_telemetry::redact::Redactor;
use literaw_telemetry::writer::SystemClock;

/// Total budget for flushing sidecars on exit (REQ-P13-12).
const SIDECAR_EXIT_FLUSH: Duration = Duration::from_secs(1);

fn init_preset_library(
    app: &tauri::App,
    presets_dir: &std::path::Path,
) -> tauri::Result<Arc<literaw_preset::PresetLibrary>> {
    // REQ-L01-17: system/user/pack preset directories scanned on a background thread.
    Ok(Arc::new(literaw_preset::PresetLibrary::open_background(
        literaw_preset::LibraryDirs {
            system_dir: app.path().resource_dir()?.join("presets"),
            user_dir: presets_dir.join("user"),
            packs_dir: presets_dir.join("packs"),
        },
    )))
}

fn mount_library(
    app: &tauri::App,
    cache_dir: &std::path::Path,
) -> Result<(), literaw_io::library::IndexError> {
    // REQ-U02-07 / REQ-U09-18: `<cache_dir>/index.db`.
    let sink = Arc::new(app.handle().clone());
    let library = Library::open(cache_dir.join("index.db"), sink)?;
    mount_thumbnails(app, &library);
    // shortcut: no node graph in the app yet, so every preset shows its placeholder; pass the
    // graph's passes here when `open_image` gets its real renderer.
    app.manage(PresetThumbs::new(cache_dir.join("preset-thumbs"), None));
    app.manage(library);
    app.manage(JobRegistry::new(app.handle().clone()));
    app.manage(BatchState::with_retouch_analysis(retouch_analysis_store(
        app.handle(),
    )));
    app.manage(XmpBatchResults::default());
    Ok(())
}

/// The service behind `literaw://`; without it the protocol answers 404.
fn mount_thumbnails(app: &tauri::App, library: &Library) {
    let config = ThumbServiceConfig::default();
    match DecoderProcessConfig::current_exe(config.workers) {
        Ok(decoder) => {
            let budget =
                compute_budget(&MachineInfo::detect(0, 0, false, GpuTier::C), 24.0, u8::MAX);
            let source = PreviewCache::new(
                Arc::new(ProcessThumbSource::new(decoder)),
                preview_capacity(&budget),
            );
            app.manage(Prefetcher::default());
            app.manage(Arc::new(ThumbnailService::new(
                library.index(),
                Arc::new(source),
                Arc::new(app.handle().clone()),
                config,
            )));
        }
        Err(err) => tracing::error!(error = %err, "thumbnail service disabled"),
    }
}

fn maybe_run_child_mode() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--smoke-test") {
        std::process::exit(literaw_app::smoke::run(args.next().as_deref()));
    }
    // Run the isolated thumbnail decoder child before logging or Tauri start (ADR-014, DEC-018).
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--thumb-decoder")
    {
        std::process::exit(literaw_app::library::thumb_source::run_decoder_worker_stdio());
    }
    // Run the crash monitor before logging or Tauri start to keep its RSS minimal (REQ-F06-08).
    match parse_monitor_arg(std::env::args_os().skip(1)) {
        MonitorMode::Monitor(socket) => {
            let crash_dir = literaw_telemetry::crash::inherited_crash_dir()
                .unwrap_or_else(|| app_paths().crash_dir());
            std::process::exit(run_crash_monitor(&socket, &crash_dir));
        }
        MonitorMode::MissingSocket => {
            eprintln!("--crash-monitor requires a socket argument");
            std::process::exit(2);
        }
        MonitorMode::Normal => {}
    }
}

/// A05 for preview, export and `mask_ai_generate`. A failure leaves the rest of the app usable.
fn mount_ai_masks(
    app: &tauri::App,
    ai: &AiState,
    cache_dir: &std::path::Path,
) -> tauri::Result<()> {
    let ort = if cfg!(windows) {
        "onnxruntime.dll"
    } else {
        "libonnxruntime.so"
    };
    let ort = app.path().resource_dir()?.join("ort").join(ort);
    if let Err(e) = mount_scene_masks(app.handle(), ai, cache_dir, ort) {
        tracing::warn!(code = e.code.as_str(), "scene mask service unavailable");
    }
    Ok(())
}

fn open_ai(
    app: &tauri::App,
    paths: &AppPaths,
    models_dir: std::path::PathBuf,
) -> Result<Arc<AiState>, Box<dyn std::error::Error>> {
    let config = AiConfig {
        data_dir: paths.data_local().to_path_buf(),
        bundled_dir: app.path().resource_dir()?.join("resources/models"),
        policy: Policy::production(),
        base_url: format!("https://{MODELS_HOST}"),
        backoff: [1, 2, 4].map(Duration::from_secs),
    };
    let events = Arc::new(app.handle().clone());
    Ok(Arc::new(AiState::with_models_dir(
        config, events, models_dir,
    )?))
}

/// `app_get_info` waits for the result; starting before the webview keeps the UI bootstrap fast.
fn start_gpu_detection(app: &tauri::App, settings: Settings) {
    let gpu = Arc::clone(&app.state::<Arc<GpuSwitchState>>());
    tauri::async_runtime::spawn_blocking(move || gpu.detect(&settings));
}

/// Windows are `create: false` so the WebView2 user data follows the portable root.
fn create_windows(app: &tauri::App, paths: &AppPaths) -> tauri::Result<()> {
    for window in &app.config().app.windows {
        let mut builder = WebviewWindowBuilder::from_config(app.handle(), window)?;
        if cfg!(windows) || paths.is_portable() {
            builder = builder.data_directory(paths.webview_data());
        }
        builder.build()?;
    }
    Ok(())
}

fn app_paths() -> &'static AppPaths {
    AppPaths::current().unwrap_or_else(|err| {
        eprintln!("LiteRAW Studio failed to start: {err}");
        std::process::exit(1);
    })
}
fn main() {
    maybe_run_child_mode();
    let paths = app_paths();
    if let Err(err) = webview_check::preflight(paths, webview_check::runtime_available) {
        err.show();
        std::process::exit(err.exit_code());
    }
    let crash_dir = paths.crash_dir();

    // Load settings before logging starts so `paths.logs_dir` can configure the log directory
    // (REQ-U09-01, REQ-F06-19).
    let settings_store = Arc::new(SettingsStore::load(paths.config().join("settings.json")));
    let _telemetry = init_telemetry(&settings_store, paths, &crash_dir);

    // One writer per process (REQ-P13-13); sessions reach it through Tauri state.
    let writer = Arc::new(SidecarWriter::start());
    let builder = literaw_app::ipc::builder();
    let invoke_handler = builder.invoke_handler();
    let (ledger, node_cache) = memory_ledger(&settings_store.get());
    let cpu_pool = match CpuPool::new(settings_store.get().performance.threads as usize) {
        Ok(pool) => Arc::new(Mutex::new(pool)),
        Err(err) => {
            eprintln!("LiteRAW Studio failed to start: {err}");
            std::process::exit(1);
        }
    };
    let app = match tauri::Builder::default()
        .plugin(single_instance::plugin())
        .plugin(literaw_app::gpu_switch::startup_plugin())
        .register_asynchronous_uri_scheme_protocol("literaw", literaw_app::protocol::handle)
        .plugin(
            tauri::plugin::Builder::<_, ()>::new("crash-ledger")
                .setup(move |app, _| {
                    let crashes = CrashLedger::new(crash_dir);
                    let safe_mode = crashes
                        .record_start(SystemTime::now())
                        .inspect_err(|err| tracing::warn!(error = %err, "crash ledger unavailable"))
                        .unwrap_or(false);
                    app.manage(session_registry(app, safe_mode));
                    app.manage(crashes);
                    Ok(())
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .manage(PendingPaths::default())
        .manage(Arc::<GpuSwitchState>::default())
        .manage(Arc::<literaw_app::ipc::mask_overlay::MaskOverlays>::default())
        .manage(settings_store)
        .manage(Arc::new(StorageState::for_paths(paths)))
        .manage(writer.clone())
        .manage(EstimateSamples::default())
        .manage(ledger)
        .manage(cpu_pool.clone())
        .setup(move |app| {
            builder.mount_events(app)?;

            let storage = app.state::<Arc<StorageState>>();
            let current = app.state::<Arc<SettingsStore>>().get();
            let cache_dir = storage.resolve_dir(MovableDir::Cache, &current);
            let presets_dir = storage.resolve_dir(MovableDir::Presets, &current);
            let models_dir = storage.resolve_dir(MovableDir::Models, &current);
            mount_library(app, &cache_dir)?;
            // REQ-P10-01: shipped lensfun data, then `%APPDATA%/LiteRAW/lensfun-db`.
            app.manage(LensDbHandle::start(vec![
                app.path().resource_dir()?.join("lensfun"),
                paths.config().join("lensfun-db"),
            ]));
            app.manage(init_preset_library(app, &presets_dir)?);
            app.manage(ProfilesDir(paths.config().join("profiles")));
            let ai = open_ai(app, paths, models_dir)?;
            wire_settings(app, &ai, &cpu_pool);
            mount_ai_masks(app, &ai, &cache_dir)?;
            app.manage(ai);
            mount_preview(app.handle(), node_cache);
            mount_export(app.handle());
            app.state::<ExportRunner>().queue().restore(
                &app.state::<JobRegistry>(),
                paths.data_local().join("queue/queue.json"),
            );
            single_instance::start(app.handle());
            create_windows(app, paths)?;
            notify_crash_pending(app.handle());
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
    app.run(move |app, event| {
        // Flush every unsaved sidecar before the process exits (REQ-P13-12).
        if let RunEvent::ExitRequested { .. } = event {
            for (_, res) in writer.flush_all(SIDECAR_EXIT_FLUSH) {
                if let Err(err) = res {
                    tracing::error!(error = %err, "sidecar flush on exit failed");
                }
            }
        }
        if let RunEvent::Exit = event
            && let Err(err) = app.state::<CrashLedger>().record_clean_exit()
        {
            tracing::warn!(error = %err, "failed to record clean exit");
        }
    });
}

fn init_telemetry(
    settings_store: &SettingsStore,
    paths: &AppPaths,
    crash_dir: &std::path::Path,
) -> (
    Option<literaw_telemetry::init::LogHandle>,
    Option<literaw_telemetry::crash::CrashGuard>,
) {
    let settings = settings_store.get();
    // shortcut: zero salt until per-install salt storage lands.
    let log = init_logging(LogOptions {
        logs_dir: paths.logs_dir(settings.paths.logs_dir.as_deref().map(std::path::Path::new)),
        directive: std::env::var("LITERAW_LOG").ok(),
        console: cfg!(debug_assertions),
        clock: Arc::new(SystemClock),
        redactor: Redactor::new([0; 16], std::env::var("USERNAME").ok()),
    })
    .inspect_err(|err| eprintln!("logging disabled: {err}"))
    .ok();
    settings_store.log_load_report();
    // Spawn out-of-process crash monitor and install crash-handler (falls back in-process on error;
    // REQ-F06-08, REQ-F06-09).
    let crash = attach_crash_handler(crash_dir)
        .inspect_err(|err| tracing::warn!(error = %err, "crash handler disabled"))
        .ok();
    (log, crash)
}

/// The memory ledger and the node cache it counts.
fn memory_ledger(s: &Settings) -> (Arc<AtomicLedger>, Arc<MemoryNodeCache>) {
    // shortcut: no wgpu adapter yet, so the lowest tier; no image open, so 24 MP.
    // `performance.max_sessions` is read at startup; nothing re-reads the budget yet.
    let max_sessions = u8::try_from(s.performance.max_sessions).unwrap_or(3);
    let budget = compute_budget(
        &MachineInfo::detect(0, 0, false, GpuTier::C),
        24.0,
        max_sessions,
    );
    let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
        gpu_bytes: budget.vram_preview,
        cpu_bytes: budget.node_cache_cpu,
    }));
    let ledger = AtomicLedger::new(&budget, Arc::clone(&cache) as _);
    (Arc::new(ledger), cache)
}

/// Applies the current settings, then every later change.
fn session_registry(app: &tauri::AppHandle, safe_mode: bool) -> SessionRegistry {
    let sessions = SessionRegistry::new(safe_mode);
    sessions.bind_guard_events(emit_sink(app.clone()));
    sessions
}

fn wire_settings(app: &tauri::App, ai: &Arc<AiState>, pool: &Arc<Mutex<CpuPool>>) {
    literaw_app::i18n::install(app);
    let store = app.state::<Arc<SettingsStore>>().inner();
    app.manage(literaw_app::privacy::PrivacyState::open(
        Arc::clone(store),
        literaw_app::privacy::SENTRY_DSN,
    ));
    start_gpu_detection(app, store.get());
    let library = app.state::<Library>().inner().clone();
    let thumbs = app
        .try_state::<Arc<ThumbnailService>>()
        .map(|t| Arc::clone(t.inner()));
    apply_changed(
        &["/".to_owned()],
        &store.get(),
        ai,
        pool,
        &library,
        thumbs.as_deref(),
    );
    let (live, ai, pool) = (Arc::clone(store), Arc::clone(ai), Arc::clone(pool));
    store.subscribe(move |paths| {
        apply_changed(paths, &live.get(), &ai, &pool, &library, thumbs.as_deref());
    });
}

/// Applies the settings in `paths` (JSON Pointers; `/` = everything) to what used a constant:
/// `performance.threads`, `cache.thumbs_max_gb`, `cache.ai_max_mb`, `privacy.air_gapped`,
/// `sidecar.history_persist` (REQ-U09-14, -16, REQ-U02-09). `paths.logs_dir` is read at startup
/// only (REQ-F06-19).
fn apply_changed(
    paths: &[String],
    s: &Settings,
    ai: &AiState,
    pool: &Mutex<CpuPool>,
    library: &Library,
    thumbs: Option<&ThumbnailService>,
) {
    let hit = |prefix: &str| paths.iter().any(|p| p == "/" || p.starts_with(prefix));
    if hit("/performance") {
        apply_threads(pool, s);
    }
    if hit("/cache") {
        library.apply_settings(s);
        if let Some(thumbs) = thumbs {
            thumbs.apply_settings(s);
        }
    }
    if hit("/cache") || hit("/privacy") {
        ai.apply_settings(s);
    }
    if hit("/sidecar") {
        set_history_persist(s.sidecar.history_persist);
    }
}

fn apply_threads(pool: &Mutex<CpuPool>, s: &Settings) {
    let mut pool = pool.lock().unwrap_or_else(PoisonError::into_inner);
    if let Err(err) = pool.set_threads(s.performance.threads as usize) {
        tracing::warn!(error = %err, "cpu pool not resized");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-INT-SET-006: changing `performance.threads` resizes the pool without a restart.
    #[test]
    fn threads_setting_resizes_pool() {
        let pool = Mutex::new(CpuPool::new(1).expect("pool"));
        let mut s = Settings::default();
        s.performance.threads = 2;
        apply_threads(&pool, &s);
        assert_eq!(pool.lock().expect("lock").threads(), 2);
    }
}
