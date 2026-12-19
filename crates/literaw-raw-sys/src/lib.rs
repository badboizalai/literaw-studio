//! `literaw-raw-sys` — raw FFI bindings and LibRaw build (unsafe).
//!
//! Spike crate (SPEC-F01, `contracts/raw-sys-build.md`). Only bindgen output restricted by the
//! `libraw_*` / `LIBRAW_*` allowlist is exposed; the safe API belongs to `literaw-raw` (SPEC-P01).
//! Bindings are committed per target under `src/bindings/<target>.rs` (Q4); `build.rs` picks them
//! or regenerates them with feature `regen-bindings`.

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
    unnecessary_transmutes
)]
mod bindings {
    include!(env!("LITERAW_BINDINGS"));
}
pub use bindings::*;

/// Facts recorded by `build.rs` about how LibRaw was located/built.
pub mod build_info {
    /// Route label (`decode-report.schema.json` enum), e.g. `B-cmake`, `L1-submodule`.
    pub const ROUTE: &str = env!("LITERAW_RAW_ROUTE");
    /// `dynamic` or `static`.
    pub const LINK: &str = env!("LITERAW_RAW_LINK");
    /// Library name passed to the linker (`libraw`, `raw_r`, `raw`, `raw_static`).
    pub const LINK_NAME: &str = env!("LITERAW_RAW_LINK_NAME");
    /// LibRaw version of the headers used for the bindings (`major.minor.patch`).
    pub const HEADER_VERSION: &str = env!("LITERAW_RAW_HEADER_VERSION");
    /// Pinned LibRaw release tag of `third_party/libraw`.
    pub const PINNED_VERSION: &str = env!("LITERAW_RAW_PINNED_VERSION");
    /// Commit SHA of the vendored sources (empty when not built from `third_party/libraw`).
    pub const SOURCE_SHA: &str = env!("LITERAW_RAW_SOURCE_SHA");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    // TC-INT-SPKRAW-004: the committed bindings (incl. bindgen layout asserts) compile for this
    // target and the test binary links LibRaw; on Windows the link is dynamic (REQ-F01-04).
    #[test]
    fn links_libraw_matching_header_version() {
        // SAFETY: `libraw_version` takes no arguments and returns a static NUL-terminated string.
        let version = unsafe { CStr::from_ptr(libraw_version()) }.to_string_lossy();
        assert!(
            version.starts_with(build_info::HEADER_VERSION),
            "runtime {version} vs headers {}",
            build_info::HEADER_VERSION
        );

        let expected = build_info::HEADER_VERSION
            .split('.')
            .map(|p| p.parse::<i32>().unwrap())
            .fold(0, |acc, p| (acc << 8) | p);
        // SAFETY: `libraw_versionNumber` takes no arguments and has no side effects.
        assert_eq!(unsafe { libraw_versionNumber() }, expected);

        // SAFETY: `libraw_init(0)` allocates a `libraw_data_t` (null on failure, checked below);
        // the non-null handle is released exactly once by `libraw_close`.
        unsafe {
            let handle = libraw_init(0);
            assert!(!handle.is_null());
            libraw_close(handle);
        }

        if cfg!(windows) {
            assert_eq!(
                build_info::LINK,
                "dynamic",
                "Windows must link LibRaw as a DLL"
            );
        }
    }
}
