use tauri_build::{AppManifest, Attributes};

/// Must equal the `collect_commands!` list in `src/ipc/mod.rs` (checked by tools/capability-audit).
fn main() {
    let manifest = AppManifest::new().commands(&[
        "app_ping",
        "app_get_info",
        "app_get_state",
        "app_get_memory",
        "job_cancel",
        "exp_preset_list",
        "exp_preset_save",
        "exp_preset_delete",
        "exp_estimate",
        "exp_preview_name",
        "look_import_lut",
        "look_import_lut_bytes",
        "look_list",
        "look_remove",
        "look_export_cube",
        "curve_sample",
        "dev_get_params",
        "dev_set_params",
        "dev_reset_params",
        "dev_undo",
        "dev_redo",
        "dev_history_list",
        "dev_history_goto",
        "dev_color_sample",
        "hsl_tat_patch",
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
        "dev_compare_set",
        "geom_view_map",
        "lib_pick_folder",
        "lib_open_path",
        "lib_list_folders",
        "lib_scan_folder",
        "lib_list_images",
        "lib_get_summary",
        "lib_refresh",
    ]);
    if let Err(e) = tauri_build::try_build(Attributes::new().app_manifest(manifest)) {
        eprintln!("tauri build failed: {e:#}");
        std::process::exit(1);
    }
}
