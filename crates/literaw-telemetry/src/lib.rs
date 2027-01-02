//! Telemetry support crate (SPEC-F06): redaction, logging, spans, panic, crash monitor.
pub mod bundle;
pub mod crash;
pub mod init;
pub mod panic;
pub mod privacy;
pub mod redact;
pub mod retention;
pub mod spans;
pub mod writer;
