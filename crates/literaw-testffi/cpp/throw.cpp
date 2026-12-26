#include <stdexcept>

namespace {
[[noreturn]] void throw_runtime_error() {
    throw std::runtime_error("literaw_testffi: deliberate uncaught C++ exception");
}
}  // namespace

// On Windows, throwing out of extern "C" raises an unhandled C++ SEH exception (0xE06D7363),
// which triggers crash-handler's SetUnhandledExceptionFilter in Phase 1 before any unwinding.
// On non-Windows (Itanium ABI), Rust's lang_start catch_unwind would otherwise unwind and drop
// CrashGuard before aborting on a foreign exception; marking noexcept makes C++ invoke
// std::terminate -> SIGABRT directly at the FFI boundary while CrashGuard is still attached.
#ifdef _WIN32
extern "C" void literaw_testffi_throw_cpp() {
    throw_runtime_error();
}
#else
extern "C" void literaw_testffi_throw_cpp() noexcept {
    throw_runtime_error();
}
#endif
