//! Test-only C++ FFI helper that throws an uncaught exception (SPEC-F06 T-F06-07, AC-F06-06).
//!
//! Linked only into test targets and `literaw-app`'s opt-in `debug-commands` feature; never
//! included in release builds.

unsafe extern "C" {
    fn literaw_testffi_throw_cpp() -> !;
}

/// Calls into C++ and throws an uncaught `std::runtime_error` to exercise native crash handling.
///
/// This function never returns normally: the uncaught C++ exception hits the `noexcept` FFI
/// boundary and terminates via `std::terminate` (`SIGABRT`) on both Windows and Unix.
pub fn throw_cpp_exception() -> ! {
    // SAFETY: `literaw_testffi_throw_cpp` is compiled by `build.rs` with no pointer arguments or
    // preconditions; it intentionally throws an uncaught C++ exception for crash-handler tests.
    unsafe { literaw_testffi_throw_cpp() }
}
