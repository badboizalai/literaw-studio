//! Command groups outside `ipc::commands`.
#[cfg(any(test, feature = "debug-commands"))]
pub mod debug;
pub mod diagnostics;
pub mod lib;
pub mod onboarding;
