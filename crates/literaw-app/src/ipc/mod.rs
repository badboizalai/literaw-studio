//! Typed IPC layer (SPEC-F04). Commands live in [`commands`]; no `#[specta::specta]` (CHG-010).
pub mod ai;
pub mod commands;
pub mod compare;
pub mod error;
pub mod events;
pub mod frames;
pub mod geom;
pub mod gpu;
pub mod guard;
pub mod heal;
pub mod jobs;
pub mod look;
pub mod mask;
pub mod mask_ai;
pub mod mask_overlay;
pub mod retouch_blemish;
pub mod retouch_faces;
pub mod retouch_guardrails;
pub mod retouch_liquify;
pub mod retouch_skin;
pub mod settings;
pub mod storage;
pub mod version;

use tauri_specta::{
    Builder, Commands, ErrorHandlingMode, Events, collect_commands, collect_events,
};

/// Single source of truth for the command list (used by the app and `gen-contracts`).
#[must_use]
#[allow(clippy::too_many_lines)] // one line per command
pub fn commands() -> Commands<tauri::Wry> {
    let base = collect_commands![
        commands::app_ping,
        version::app_get_info,
        version::app_get_state,
        crate::shell::app_memory::app_get_memory,
        commands::job_cancel,
        commands::exp_start,
        commands::exp_cancel,
        commands::exp_pending_prompt,
        commands::exp_resolve_conflict,
        commands::exp_resume_after_error,
        commands::exp_preset_list,
        commands::exp_preset_save,
        commands::exp_preset_delete,
        commands::exp_estimate,
        commands::exp_preview_name,
        crate::commands::queue::exp_queue_list,
        crate::commands::queue::exp_pause,
        crate::commands::queue::exp_resume,
        crate::commands::queue::exp_queue_reorder,
        crate::commands::queue::exp_queue_retry_failed,
        crate::commands::queue::exp_queue_discard,
        commands::look_import_lut,
        commands::look_import_lut_bytes,
        commands::look_list,
        commands::look_remove,
        commands::look_export_cube,
        crate::develop::curve_commands::curve_sample,
        crate::profiles::commands::dev_list_profiles,
        crate::profiles::commands::profile_import_dcp,
        crate::session::commands::dev_open_image,
        crate::session::commands::dev_close_image,
        crate::session::commands::dev_set_viewport,
        crate::session::commands::dev_frame_consumed,
        crate::session::commands::dev_get_params,
        crate::session::commands::dev_set_params,
        crate::session::commands::dev_reset_params,
        crate::session::commands::dev_param_catalog,
        crate::session::history_commands::dev_undo,
        crate::session::history_commands::dev_redo,
        crate::session::history_commands::dev_history_list,
        crate::session::history_commands::dev_history_goto,
        crate::develop::color_sample_commands::dev_color_sample,
        crate::develop::color_sample_commands::hsl_tat_patch,
        crate::develop::auto_commands::dev_auto_tone,
        crate::develop::wb_commands::dev_wb_info,
        crate::develop::wb_commands::dev_wb_pick,
        commands::dev_memory_stats,
        ai::ai_models_list,
        ai::ai_model_ensure,
        ai::ai_model_download,
        ai::ai_model_delete,
        ai::ai_model_import_offline,
        ai::ai_get_runtime,
        ai::ai_list_adapters,
        ai::ai_reset_health,
        ai::ai_cache_purge,
        retouch_faces::ret_analyze_faces,
        retouch_faces::ret_face_landmarks_stream,
        retouch_blemish::ret_blemish_detect,
        retouch_blemish::ret_blemish_apply,
        retouch_skin::ret_apply_auto,
        retouch_skin::ret_layer_upsert,
        retouch_skin::ret_layer_delete,
        retouch_skin::ret_get_metrics,
        retouch_skin::ret_set_overlay,
        retouch_guardrails::guard_list,
        retouch_guardrails::guard_action,
        retouch_guardrails::guard_dismiss,
        retouch_guardrails::guard_apply_full,
        retouch_liquify::ret_liquify_brush_begin,
        retouch_liquify::ret_liquify_brush_append,
        retouch_liquify::ret_liquify_brush_end,
        retouch_liquify::ret_liquify_brush_cancel,
        retouch_liquify::ret_liquify_overlay,
        compare::dev_compare_set,
        compare::geom_view_map,
        geom::geom_rotate,
        geom::geom_fit_crop,
        geom::geom_set_uncropped,
        mask::mask_create,
        mask_ai::mask_ai_generate,
        mask_ai::ai_parsing_capability,
        mask::mask_update,
        mask::mask_set_adjust,
        mask::mask_component_add,
        mask::mask_component_update,
        mask::mask_component_delete,
        mask::mask_component_reorder,
        mask::mask_delete,
        mask::mask_duplicate,
        mask::mask_reorder,
        mask::mask_rename,
        mask::mask_stroke_begin,
        mask::mask_stroke_append,
        mask::mask_stroke_end,
        mask::mask_stroke_cancel,
        mask::mask_brush_stroke,
        mask::mask_merge_strokes,
        mask_overlay::mask_set_overlay,
        mask_overlay::mask_get_overlay,
        heal::heal_add,
        heal::heal_stroke_begin,
        heal::heal_stroke_append,
        heal::heal_stroke_end,
        heal::heal_stroke_cancel,
        heal::heal_update,
        heal::heal_pick_again,
        heal::heal_remove_op,
        heal::heal_clear_all,
        heal::heal_list,
        heal::heal_cancel,
        crate::commands::lib::lib_pick_folder,
        crate::commands::lib::lib_open_path,
        crate::commands::lib::lib_list_folders,
        crate::commands::lib::lib_scan_folder,
        crate::commands::lib::lib_list_images,
        crate::commands::lib::lib_get_summary,
        crate::commands::lib::lib_prefetch,
        crate::commands::lib::lib_get_metadata,
        crate::commands::lib::lib_refresh,
        crate::commands::batch::batch_copy,
        crate::commands::batch::batch_paste,
        crate::commands::batch::batch_sync,
        crate::commands::batch::batch_undo,
        crate::commands::batch::batch_match,
        crate::commands::batch::batch_auto_sync_set,
        crate::commands::batch::batch_auto_sync_get,
        crate::commands::lib::lib_undo,
        crate::commands::lib::lib_redo,
        crate::commands::lib::lib_set_rating,
        crate::commands::lib::lib_set_flag,
        crate::commands::lib::lib_set_label,
        crate::commands::lib::lib_cache_info,
        settings::settings_get,
        settings::settings_load_report,
        settings::settings_set,
        settings::settings_reset,
        gpu::gpu_list_adapters,
        gpu::gpu_select,
        storage::cache_stats,
        storage::app_clear_cache,
        storage::paths_move,
        crate::preset::preview::preset_preview,
        crate::preset::preview::preset_preview_end,
        crate::preset::commands::preset_apply,
        crate::preset::commands::preset_set_amount,
        crate::preset::commands::preset_amount_state,
        crate::context::commands::ctx_list,
        crate::context::commands::ctx_get,
        crate::context::commands::ctx_set_for_images,
        crate::context::commands::ctx_apply,
        crate::preset::library_commands::preset_list,
        crate::preset::library_commands::preset_get,
        crate::preset::library_commands::preset_import_file,
        crate::preset::library_commands::preset_rename,
        crate::preset::library_commands::preset_favorite,
        crate::preset::library_commands::preset_move,
        crate::preset::library_commands::preset_reorder,
        crate::preset::library_commands::preset_delete,
        crate::preset::xmp_commands::preset_import_xmp,
        crate::preset::xmp_commands::preset_import_xmp_batch,
        crate::preset::xmp_commands::preset_import_xmp_batch_result,
        crate::preset::save::preset_save,
        crate::preset::save::preset_export,
        crate::preset::pack_commands::preset_import_pack,
        crate::preset::pack_commands::preset_uninstall_pack,
        crate::commands::onboarding::onboarding_get_state,
        crate::commands::onboarding::onboarding_set_state,
        crate::commands::onboarding::samples_list,
        crate::commands::onboarding::samples_open,
        crate::commands::onboarding::app_gpu_selftest,
        crate::commands::diagnostics::app_log_frontend,
        crate::commands::diagnostics::app_crash_list,
        crate::commands::diagnostics::app_crash_dismiss,
        crate::commands::diagnostics::app_diagnostics_preview,
        crate::commands::diagnostics::app_diagnostics_create,
        crate::privacy::commands::priv_get_consent,
        crate::privacy::commands::priv_set_consent
    ];
    #[cfg(feature = "debug-commands")]
    {
        merge_commands(base, debug_commands())
    }
    #[cfg(not(feature = "debug-commands"))]
    base
}

#[cfg(feature = "debug-commands")]
fn debug_commands() -> Commands<tauri::Wry> {
    collect_commands![crate::commands::debug::dev_debug_crash]
}

#[cfg(feature = "debug-commands")]
fn merge_commands<R: tauri::Runtime>(first: Commands<R>, second: Commands<R>) -> Commands<R> {
    let (h1, c1) = tauri_specta::internal::into_parts(first);
    let (h2, c2) = tauri_specta::internal::into_parts(second);
    tauri_specta::internal::command(
        move |invoke| {
            if invoke.message.command() == "dev_debug_crash" {
                h2(invoke)
            } else {
                h1(invoke)
            }
        },
        move |types| {
            let mut cmds = c1(types);
            cmds.extend(c2(types));
            cmds
        },
    )
}

/// Single source of truth for registered typed IPC events (SPEC-F04).
#[must_use]
pub fn events() -> Events {
    collect_events![
        events::DevParamsChanged,
        events::DevDegraded,
        events::DevRenderState,
        events::DevOpenFailed,
        events::DevMaskState,
        events::DevHealState,
        events::DevGuardChanged,
        events::DevGuardMeter,
        events::DevGuardLimit,
        events::DevGuardBatch,
        crate::session::frames::DevPreviewFrame,
        crate::session::events::DevSidecarState,
        crate::session::history_commands::DevHistoryChanged,
        events::SettingsChanged,
        events::AppLocaleChanged,
        events::AppOpenPaths,
        crate::commands::diagnostics::AppCrashPending,
        crate::library::LibScanProgress,
        crate::library::LibChanged,
        crate::library::LibThumbReady,
        crate::library::meta_ops::LibSidecarError,
        jobs::JobProgress,
        jobs::JobDone,
        jobs::JobFailed,
        jobs::JobCancelled,
        jobs::JobPaused,
        jobs::JobQueueChanged,
        events::AiModelRequired,
        events::AiModelReady,
        events::AiModelState,
        events::AiRuntimeChanged,
    ]
}

/// tauri-specta builder. `Result` mode: `IpcError` arrives typed as `{status:"error"}`.
/// BigInt stays at the default (Fail): never call `dangerously_cast_bigints_to_number()`.
#[must_use]
pub fn builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .error_handling(ErrorHandlingMode::Result)
        .commands(commands())
        .events(events())
        .typ::<events::ParamsVersion>()
        .typ::<crate::batch::SyncReport>()
        .typ::<crate::export::job::ExportJobSummary>()
}
