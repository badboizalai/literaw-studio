//! Command groups outside `ipc::commands`.
pub mod batch;
#[cfg(any(test, feature = "debug-commands"))]
pub mod debug;
pub mod lib;
pub mod onboarding;
