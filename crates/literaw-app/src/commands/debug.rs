//! Dev/test-only crash trigger IPC command (`dev_debug_crash`, SPEC-F06 T-F06-07, AC-F06-05/06).
//!
//! Compiled ONLY under `cfg(any(test, feature = "debug-commands"))`; absent from release builds.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::ipc::error::IpcError;
use crate::ipc::guard::{IpcResult, ipc_guard};

/// Crash mode accepted by [`dev_debug_crash`] (SPEC-F06 §7, AC-F06-05, AC-F06-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DebugCrashKind {
    Panic,
    AccessViolation,
    StackOverflow,
    Abort,
    CppThrow,
}

/// Triggers a deliberate crash of the requested kind for crash-handler / panic-hook verification.
///
/// - `panic` runs inside [`ipc_guard`]: the panic hook writes `crash/*-panic.json` and unwinds,
///   then `ipc_guard` catches it and returns `E_UNKNOWN` so the app remains responsive (AC-F06-05).
/// - Native crash kinds (`access_violation`, `stack_overflow`, `abort`, `cpp_throw`) execute
///   outside `catch_unwind` so they terminate the process natively and produce a minidump via
///   `crash-handler` + `minidumper` (AC-F06-06).
///
/// # Errors
/// Returns `IpcError` (`ErrorCode::Unknown`) when `kind` is [`DebugCrashKind::Panic`]. Native
/// kinds terminate the process and do not return.
#[tauri::command]
pub async fn dev_debug_crash(kind: DebugCrashKind) -> IpcResult<()> {
    match kind {
        DebugCrashKind::Panic => {
            ipc_guard::<(), IpcError, _, _>("dev_debug_crash", || async move {
                trigger_crash(DebugCrashKind::Panic)
            })
            .await
        }
        native => trigger_crash(native),
    }
}

/// Executes the requested deliberate crash immediately. Never returns normally.
///
/// # Panics
/// Always panics when `kind` is [`DebugCrashKind::Panic`].
pub fn trigger_crash(kind: DebugCrashKind) -> ! {
    match kind {
        DebugCrashKind::Panic => panic!("dev_debug_crash: deliberate panic"),
        DebugCrashKind::AccessViolation => trigger_access_violation(),
        DebugCrashKind::StackOverflow => trigger_stack_overflow(),
        DebugCrashKind::Abort => trigger_abort(),
        DebugCrashKind::CppThrow => literaw_testffi::throw_cpp_exception(),
    }
}

fn trigger_access_violation() -> ! {
    // SAFETY: Non-null, 16-byte aligned address inside the unmapped zero page; satisfies Rust
    // debug pointer precondition checks and reliably raises SIGSEGV / EXCEPTION_ACCESS_VIOLATION.
    unsafe {
        std::ptr::write_volatile(std::ptr::without_provenance_mut::<u8>(0x10), 0x42);
    }
    trigger_abort()
}

#[allow(unconditional_recursion)]
#[inline(never)]
fn recurse_forever(depth: usize) -> usize {
    let mut buf = std::hint::black_box([0u8; 256]);
    buf[0] = u8::try_from(depth & 0xFF).unwrap_or(0);
    let _ = std::hint::black_box(&buf);
    recurse_forever(depth.wrapping_add(1)).wrapping_add(usize::from(buf[0]))
}

fn trigger_stack_overflow() -> ! {
    literaw_telemetry::crash::reserve_thread_stack_guarantee();
    let _ = std::hint::black_box(recurse_forever(0));
    trigger_abort()
}

fn trigger_abort() -> ! {
    unsafe extern "C" {
        fn abort() -> !;
    }
    // SAFETY: Deliberate C `abort()` call raising `SIGABRT` for crash-handler verification
    // (caught by `crash-handler` on both Windows and Linux, unlike MSVC `__fastfail`).
    unsafe { abort() }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::ipc::error::ErrorCode;
    use literaw_telemetry::panic::{PanicContext, SystemSummary, install_panic_hook};
    use literaw_telemetry::redact::Redactor;
    use std::fs;
    use std::sync::Arc;

    // TC-INT-LOG-001: wire deserialization covers all 5 documented `dev_debug_crash` kinds.
    #[test]
    fn tc_int_log_001_debug_crash_kind_wire_names() {
        for (wire, expected) in [
            ("\"panic\"", DebugCrashKind::Panic),
            ("\"access_violation\"", DebugCrashKind::AccessViolation),
            ("\"stack_overflow\"", DebugCrashKind::StackOverflow),
            ("\"abort\"", DebugCrashKind::Abort),
            ("\"cpp_throw\"", DebugCrashKind::CppThrow),
        ] {
            let parsed: DebugCrashKind = serde_json::from_str(wire).unwrap();
            assert_eq!(parsed, expected);
        }
    }

    // TC-UNIT-LOG-005 / AC-F06-05: `dev_debug_crash{kind:"panic"}` writes `crash/*-panic.json`
    // and returns E_UNKNOWN so the app remains responsive.
    #[tokio::test]
    async fn tc_unit_log_005_dev_debug_crash_panic_writes_report_and_returns_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let crash_dir = dir.path().join("crash");
        install_panic_hook(PanicContext {
            crash_dir: crash_dir.clone(),
            system: SystemSummary {
                app_version: "0.1.0".into(),
                build: "test".into(),
                api_version: "1".into(),
                safe_mode: false,
                os: std::env::consts::OS.into(),
                cpu: std::env::consts::ARCH.into(),
                ram_bucket_gb: 16,
                gpu: None,
                gpu_driver: None,
                backend: None,
                locale: "vi-VN".into(),
            },
            redactor: Redactor::new([1; 16], None),
            recent_log: Arc::new(Vec::new),
        });

        let err = dev_debug_crash(DebugCrashKind::Panic)
            .await
            .expect_err("panic command must return E_UNKNOWN via ipc_guard");
        assert_eq!(err.code, ErrorCode::Unknown);

        let files: Vec<_> = fs::read_dir(&crash_dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect();
        assert!(
            files.iter().any(|n| n.ends_with("-panic.json")),
            "expected *-panic.json in {crash_dir:?}, got {files:?}"
        );
    }

    // TC-INT-LOG-001: `dev_debug_crash` is registered ONLY when `feature = "debug-commands"` is on.
    #[test]
    fn tc_int_log_001_debug_command_feature_gate() {
        let mut types = specta::Types::default();
        let cmds = tauri_specta::internal::collect(&crate::ipc::commands(), &mut types);
        let present = cmds.iter().any(|c| c.name == "dev_debug_crash");
        assert_eq!(
            present,
            cfg!(feature = "debug-commands"),
            "dev_debug_crash registration must match feature = \"debug-commands\""
        );
    }
}
