use tauri_build::{AppManifest, Attributes};

/// Must equal the `collect_commands!` list in `src/ipc/mod.rs` (checked by tools/capability-audit).
#[allow(clippy::too_many_lines)] // one line per command
fn main() {
    #[cfg(windows)]
    if let Err(error) = set_ci_resource_version() {
        eprintln!("Windows version resource: {error}");
        std::process::exit(1);
    }

    let manifest = AppManifest::new().commands(&[
        "app_ping",
        "app_get_info",
        "app_get_state",
        "app_get_memory",
        "job_cancel",
        "exp_start",
        "exp_cancel",
        "exp_pending_prompt",
        "exp_resolve_conflict",
        "exp_resume_after_error",
        "exp_preset_list",
        "exp_preset_save",
        "exp_preset_delete",
        "exp_estimate",
        "exp_preview_name",
        "exp_queue_list",
        "exp_pause",
        "exp_resume",
        "exp_queue_reorder",
        "exp_queue_retry_failed",
        "exp_queue_discard",
        "look_import_lut",
        "look_import_lut_bytes",
        "look_list",
        "look_remove",
        "look_export_cube",
        "curve_sample",
        "dev_list_profiles",
        "profile_import_dcp",
        "dev_open_image",
        "dev_close_image",
        "dev_set_viewport",
        "dev_frame_consumed",
        "dev_get_params",
        "dev_set_params",
        "mask_create",
        "mask_ai_generate",
        "ai_parsing_capability",
        "mask_update",
        "mask_set_adjust",
        "mask_component_add",
        "mask_component_update",
        "mask_component_delete",
        "mask_component_reorder",
        "mask_delete",
        "mask_duplicate",
        "mask_reorder",
        "mask_rename",
        "mask_stroke_begin",
        "mask_stroke_append",
        "mask_stroke_end",
        "mask_stroke_cancel",
        "mask_brush_stroke",
        "mask_merge_strokes",
        "mask_set_overlay",
        "mask_get_overlay",
        "heal_add",
        "heal_stroke_begin",
        "heal_stroke_append",
        "heal_stroke_end",
        "heal_stroke_cancel",
        "heal_update",
        "heal_pick_again",
        "heal_remove_op",
        "heal_clear_all",
        "heal_list",
        "heal_cancel",
        "dev_reset_params",
        "dev_undo",
        "dev_redo",
        "dev_history_list",
        "dev_history_goto",
        "dev_color_sample",
        "hsl_tat_patch",
        "dev_auto_tone",
        "dev_wb_info",
        "dev_wb_pick",
        "dev_memory_stats",
        "dev_param_catalog",
        "ai_models_list",
        "ai_model_ensure",
        "ai_model_download",
        "ai_model_delete",
        "ai_model_import_offline",
        "ai_get_runtime",
        "ai_list_adapters",
        "ai_reset_health",
        "ai_cache_purge",
        "ret_analyze_faces",
        "ret_face_landmarks_stream",
        "ret_blemish_detect",
        "ret_blemish_apply",
        "ret_apply_auto",
        "ret_layer_upsert",
        "ret_layer_delete",
        "ret_get_metrics",
        "ret_set_overlay",
        "ret_liquify_brush_begin",
        "ret_liquify_brush_append",
        "ret_liquify_brush_end",
        "ret_liquify_brush_cancel",
        "ret_liquify_overlay",
        "dev_compare_set",
        "geom_view_map",
        "geom_rotate",
        "geom_fit_crop",
        "geom_set_uncropped",
        "lib_pick_folder",
        "lib_open_path",
        "lib_list_folders",
        "lib_scan_folder",
        "lib_list_images",
        "lib_get_summary",
        "lib_prefetch",
        "lib_get_metadata",
        "lib_refresh",
        "batch_copy",
        "batch_paste",
        "batch_sync",
        "batch_undo",
        "batch_match",
        "batch_auto_sync_set",
        "batch_auto_sync_get",
        "lib_undo",
        "lib_redo",
        "lib_set_rating",
        "lib_set_flag",
        "lib_set_label",
        "lib_cache_info",
        "settings_get",
        "settings_load_report",
        "settings_set",
        "settings_reset",
        "gpu_list_adapters",
        "gpu_select",
        "cache_stats",
        "app_clear_cache",
        "paths_move",
        "preset_preview",
        "preset_preview_end",
        "preset_apply",
        "preset_set_amount",
        "preset_amount_state",
        "ctx_list",
        "ctx_get",
        "ctx_set_for_images",
        "ctx_apply",
        "preset_list",
        "preset_get",
        "preset_import_file",
        "preset_rename",
        "preset_favorite",
        "preset_move",
        "preset_reorder",
        "preset_delete",
        "preset_import_xmp",
        "preset_import_xmp_batch",
        "preset_import_xmp_batch_result",
        "preset_save",
        "preset_export",
        "preset_import_pack",
        "preset_uninstall_pack",
        "onboarding_get_state",
        "onboarding_set_state",
        "samples_list",
        "samples_open",
        "app_gpu_selftest",
        "app_log_frontend",
        "app_crash_list",
        "app_crash_dismiss",
        "app_diagnostics_preview",
        "app_diagnostics_create",
    ]);
    if let Err(e) = tauri_build::try_build(Attributes::new().app_manifest(manifest)) {
        eprintln!("tauri build failed: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn set_ci_resource_version() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-env-changed=GITHUB_RUN_NUMBER");
    if std::env::var_os("GITHUB_RUN_NUMBER").is_none() {
        return Ok(());
    }

    println!("cargo:rerun-if-changed=../../scripts/sync-version.mjs");
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    let output = std::process::Command::new("node")
        .args(["../../scripts/sync-version.mjs", "--resource-config"])
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }

    // tauri-build uses the numeric SemVer build metadata as the fourth PE version field.
    // This override stays inside the build script so the bundler retains the release SemVer.
    let config = String::from_utf8(output.stdout)?;
    // SAFETY: Windows supports concurrent environment reads and writes.
    unsafe { std::env::set_var("TAURI_CONFIG", config.trim()) };
    Ok(())
}
