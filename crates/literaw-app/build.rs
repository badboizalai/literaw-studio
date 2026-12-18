use tauri_build::{AppManifest, Attributes};

/// Must equal the `collect_commands!` list in `src/ipc/mod.rs` (checked by tools/capability-audit).
fn main() {
    let manifest = AppManifest::new().commands(&["app_ping"]);
    if let Err(e) = tauri_build::try_build(Attributes::new().app_manifest(manifest)) {
        eprintln!("tauri build failed: {e:#}");
        std::process::exit(1);
    }
}
