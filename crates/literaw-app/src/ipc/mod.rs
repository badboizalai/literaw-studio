//! Typed IPC layer (SPEC-F04). Commands live in [`commands`]; no `#[specta::specta]` (CHG-010).
pub mod commands;
pub mod error;

use tauri_specta::{Builder, Commands, ErrorHandlingMode, collect_commands};

/// Single source of truth for the command list (used by the app and `gen-contracts`).
#[must_use]
pub fn commands() -> Commands<tauri::Wry> {
    collect_commands![commands::app_ping]
}

/// tauri-specta builder. `Result` mode: `IpcError` arrives typed as `{status:"error"}`.
/// BigInt stays at the default (Fail): never call `dangerously_cast_bigints_to_number()`.
#[must_use]
pub fn builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .error_handling(ErrorHandlingMode::Result)
        .commands(commands())
}
