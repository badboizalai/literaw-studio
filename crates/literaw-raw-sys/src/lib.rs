//! `literaw-raw-sys` — raw FFI bindings and LibRaw build (unsafe).
//!
//! Spike crate (SPEC-F01). Only bindgen output restricted by an allowlist (`libraw_*`) is exposed;
//! the safe API belongs to `literaw-raw` (SPEC-P01).

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_raw_sys::CRATE_NAME, "literaw-raw-sys");
/// ```
pub const CRATE_NAME: &str = "literaw-raw-sys";

#[allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    unsafe_op_in_unsafe_fn,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::unreadable_literal,
    clippy::missing_safety_doc,
    clippy::ptr_offset_with_cast,
    clippy::too_many_arguments,
    clippy::useless_transmute,
    clippy::transmute_ptr_to_ptr,
    unnecessary_transmutes
)]
mod bindings {
    include!(env!("LITERAW_BINDINGS"));
}
pub use bindings::*;

/// Facts recorded by `build.rs` about how LibRaw was located/built.
pub mod build_info {
    /// Route label (decode-report schema enum), e.g. `L1-submodule`.
    pub const ROUTE: &str = env!("LITERAW_RAW_ROUTE");
    /// `dynamic` or `static`.
    pub const LINK: &str = env!("LITERAW_RAW_LINK");
    /// Library name passed to the linker.
    pub const LINK_NAME: &str = env!("LITERAW_RAW_LINK_NAME");
    /// `cmake`, `cc`, `system`, `prebuilt` or `dir`.
    pub const BUILD_MODE: &str = env!("LITERAW_RAW_BUILD_MODE");
    /// LibRaw version of the headers used for the bindings.
    pub const HEADER_VERSION: &str = env!("LITERAW_RAW_HEADER_VERSION");
    /// Pinned LibRaw release tag.
    pub const PINNED_VERSION: &str = env!("LITERAW_RAW_PINNED_VERSION");
    /// Commit SHA of the vendored sources (empty when not vendored).
    pub const SOURCE_SHA: &str = env!("LITERAW_RAW_SOURCE_SHA");
}
