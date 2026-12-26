#include <stdexcept>

namespace {
[[noreturn]] void throw_runtime_error() {
    throw std::runtime_error("literaw_testffi: deliberate uncaught C++ exception");
}
}  // namespace

// Marking the `extern "C"` boundary `noexcept` matches Rust's `extern "C"` (nounwind) ABI and
// standard `/EHsc` C++ libraries: an uncaught C++ exception reaching the FFI boundary triggers
// `std::terminate` -> `abort()` (`SIGABRT`) immediately while `CrashGuard` is still attached,
// instead of unwinding into Rust's `lang_start` foreign-exception handler (which calls `__fastfail`
// on MSVC and bypasses `SetUnhandledExceptionFilter`).
extern "C" void literaw_testffi_throw_cpp() noexcept {
    throw_runtime_error();
}
