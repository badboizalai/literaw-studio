//! Vendored LibRaw build routes (SPEC-F01, T-F01-03, `contracts/raw-sys-build.md` §4).
//!
//! - **Route B (`build_cmake`)**: invokes `tools/libraw-cmake/CMakeLists.txt` with
//!   `BUILD_SHARED_LIBS=ON` to produce a dynamic library (`libraw.dll` + `libraw.lib` on
//!   Windows, `libraw.so` on Linux). Recommended route for Windows (satisfies LGPL-2.1
//!   dynamic-linking / relink requirement, ADR-011) and Linux dev.
//! - **Route C (`build_cc`)**: compiles the exact same 79 LibRaw C++ sources directly via
//!   `cc::Build`. Because `cc::Build::try_compile` always archives objects into a static
//!   library (`lib.exe` -> `raw_static.lib` on Windows, `ar` -> `libraw_static.a` on Linux)
//!   and cannot emit a Windows DLL + import library without an external linker step,
//!   Route C defines `LIBRAW_NODLL` on Windows and is **static-only** (not suitable for
//!   Windows LGPL-2.1 shipping; usable for Linux/internal builds).

use std::env;
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Pinned LibRaw release tag in `third_party/libraw` (REQ-F01-11, Q3).
pub const PINNED_LIBRAW_VERSION: &str = "0.22.3";

/// Pinned commit SHA for `third_party/libraw` tag `0.22.3`.
pub const PINNED_LIBRAW_COMMIT: &str = "cf02d66eb5c19d4e46df7aee0582e47a4918509a";

/// Linkage kind emitted by a vendored build route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// Dynamic library (`libraw.dll` / `libraw.so`).
    Dynamic,
    /// Static archive (`raw_static.lib` / `libraw_static.a`).
    Static,
}

impl LinkKind {
    /// Returns the Cargo `rustc-link-lib` kind prefix.
    #[must_use]
    pub const fn as_cargo_kind(self) -> &'static str {
        match self {
            Self::Dynamic => "dylib",
            Self::Static => "static",
        }
    }
}

/// Configuration for building vendored LibRaw from `third_party/libraw`.
#[derive(Debug, Clone)]
pub struct VendoredConfig {
    /// Repository root containing `tools/libraw-cmake/CMakeLists.txt`.
    pub repo_root: PathBuf,
    /// Path to the initialized `third_party/libraw` submodule checkout.
    pub third_party_dir: PathBuf,
    /// Build output directory (typically Cargo `OUT_DIR`).
    pub out_dir: PathBuf,
    /// Target OS (`CARGO_CFG_TARGET_OS`, e.g. `"windows"` or `"linux"`).
    pub target_os: String,
    /// Host triple (`HOST`).
    pub host: String,
    /// Target triple (`TARGET`).
    pub target: String,
    /// Enable zlib for DNG deflate (`USE_ZLIB`). Default `true` per contract §4.
    pub use_zlib: bool,
    /// Enable libjpeg/libjpeg-turbo for DNG lossy (`USE_JPEG`). Default `true` per contract §4.
    pub use_jpeg: bool,
}

impl VendoredConfig {
    /// Creates a config with contract defaults (`USE_ZLIB=ON`, `USE_JPEG=ON`, OpenMP/JasPer OFF).
    /// Setting `LIBRAW_NO_EXTERNAL=1` disables zlib and libjpeg for minimal/cross builds.
    #[must_use]
    pub fn from_env(
        repo_root: PathBuf,
        third_party_dir: PathBuf,
        out_dir: PathBuf,
        target_os: String,
        host: String,
        target: String,
    ) -> Self {
        let external = env_non_empty("LIBRAW_NO_EXTERNAL").as_deref() != Some("1");
        Self {
            repo_root,
            third_party_dir,
            out_dir,
            target_os,
            host,
            target,
            use_zlib: external,
            use_jpeg: external,
        }
    }
}

/// Result of a vendored LibRaw build, consumed by `build.rs` to emit Cargo link directives.
#[derive(Debug, Clone)]
pub struct VendoredBuild {
    /// Directory containing `libraw/libraw.h`.
    pub include_dir: PathBuf,
    /// Native library search directories for `cargo:rustc-link-search=native=`.
    pub lib_dirs: Vec<PathBuf>,
    /// Directory containing the runtime DLL / `.so`, if dynamic.
    pub runtime_dir: Option<PathBuf>,
    /// Library name for `cargo:rustc-link-lib=<kind>=<link_name>`.
    pub link_name: String,
    /// Whether the artifact is dynamic or static.
    pub link_kind: LinkKind,
    /// Route label matching `decode-report.schema.json`.
    pub route: &'static str,
    /// Extra native libraries required when linking statically.
    pub extra_libs: Vec<&'static str>,
}

fn env_non_empty(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.is_empty())
}

/// Reads `LIBRAW_MAJOR_VERSION.LIBRAW_MINOR_VERSION.LIBRAW_PATCH_VERSION` from
/// `<include_dir>/libraw/libraw_version.h`.
///
/// # Errors
/// Returns an error if the header cannot be read or any version macro is missing.
pub fn read_header_version(include_dir: &Path) -> Result<String, String> {
    let header = include_dir.join("libraw/libraw_version.h");
    let text = fs::read_to_string(&header)
        .map_err(|e| format!("cannot read {}: {e}", header.display()))?;
    let extract = |macro_name: &str| -> Result<String, String> {
        let prefix = format!("#define {macro_name} ");
        text.lines()
            .find_map(|line| {
                line.trim()
                    .strip_prefix(&prefix)
                    .map(|val| val.trim().to_string())
            })
            .ok_or_else(|| format!("{macro_name} not found in {}", header.display()))
    };
    Ok(format!(
        "{}.{}.{}",
        extract("LIBRAW_MAJOR_VERSION")?,
        extract("LIBRAW_MINOR_VERSION")?,
        extract("LIBRAW_PATCH_VERSION")?
    ))
}

/// Parses the `set(LIBRAW_SOURCES ...)` list from `tools/libraw-cmake/CMakeLists.txt` so Route B
/// and Route C always compile the exact same source files.
///
/// # Errors
/// Returns an error if `CMakeLists.txt` cannot be read or `LIBRAW_SOURCES` is missing/empty.
pub fn parse_cmake_sources(cmake_lists: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(cmake_lists)
        .map_err(|e| format!("cannot read {}: {e}", cmake_lists.display()))?;
    let mut in_block = false;
    let mut sources = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if !in_block {
            if line.starts_with("set(LIBRAW_SOURCES") {
                in_block = true;
            }
            continue;
        }
        if line == ")" {
            break;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        sources.push(line.to_string());
    }
    if sources.is_empty() {
        return Err(format!(
            "no LIBRAW_SOURCES entries found in {}",
            cmake_lists.display()
        ));
    }
    Ok(sources)
}

/// Detects the native link name in `lib_dir`, honoring `LIBRAW_LINK_NAME` override first.
#[must_use]
pub fn detect_link_name(lib_dir: &Path, target_os: &str) -> String {
    if let Some(override_name) = env_non_empty("LIBRAW_LINK_NAME") {
        return override_name;
    }
    if target_os == "windows" {
        for candidate in ["libraw", "raw", "raw_r", "libraw_r"] {
            if lib_dir.join(format!("{candidate}.lib")).exists() {
                return candidate.to_string();
            }
        }
        return "libraw".to_string();
    }
    "raw".to_string()
}

fn run_checked(cmd: &mut Command, label: &str) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("literaw-raw-sys: failed to spawn {label}: {e}"))?;
    if !status.success() {
        return Err(format!("literaw-raw-sys: {label} failed with {status}"));
    }
    Ok(())
}

/// Route B: builds LibRaw as a shared library (DLL on Windows, `.so` on Linux) using the
/// minimal self-written CMake wrapper at `tools/libraw-cmake/CMakeLists.txt`.
///
/// # Errors
/// Returns an error if cross-compiling, if `third_party/libraw` is missing, or if CMake fails.
pub fn build_cmake(cfg: &VendoredConfig) -> Result<VendoredBuild, String> {
    if cfg.host != cfg.target {
        return Err(format!(
            "literaw-raw-sys: cmake vendored mode does not support cross builds \
             (host {} != target {}); set LIBRAW_PREBUILT or LIBRAW_VENDOR_MODE=cc",
            cfg.host, cfg.target
        ));
    }
    if !cfg.third_party_dir.join("libraw/libraw.h").exists() {
        return Err(format!(
            "literaw-raw-sys: missing libraw/libraw.h under {}; run \
             `git submodule update --init third_party/libraw`",
            cfg.third_party_dir.display()
        ));
    }

    let cmake_bin = env_non_empty("CMAKE").unwrap_or_else(|| "cmake".to_string());
    let cmake_src = cfg.repo_root.join("tools/libraw-cmake");
    let build_dir = cfg.out_dir.join("cmake-build");
    let install_dir = cfg.out_dir.join("install");
    // A shared CARGO_TARGET_DIR (several worktrees) reuses this OUT_DIR: CMake refuses a cache
    // configured for another source path, so start clean when the cached source differs.
    if stale_cmake_cache(&build_dir, &cmake_src) {
        let _ = std::fs::remove_dir_all(&build_dir);
        let _ = std::fs::remove_dir_all(&install_dir);
    }
    let on_off = |flag: bool| if flag { "ON" } else { "OFF" };

    let mut configure = Command::new(&cmake_bin);
    configure
        .arg("-S")
        .arg(&cmake_src)
        .arg("-B")
        .arg(&build_dir)
        .arg(format!("-DLIBRAW_SRC={}", cfg.third_party_dir.display()))
        .arg("-DCMAKE_BUILD_TYPE=Release")
        .arg("-DBUILD_SHARED_LIBS=ON")
        .arg("-DLIBRAW_USE_OPENMP=OFF")
        .arg("-DLIBRAW_USE_JASPER=OFF")
        .arg(format!("-DLIBRAW_USE_ZLIB={}", on_off(cfg.use_zlib)))
        .arg(format!("-DLIBRAW_USE_JPEG={}", on_off(cfg.use_jpeg)));

    if let Some(toolchain) = env_non_empty("CMAKE_TOOLCHAIN_FILE") {
        configure.arg(format!("-DCMAKE_TOOLCHAIN_FILE={toolchain}"));
    }
    if let Some(prefix_path) = env_non_empty("CMAKE_PREFIX_PATH") {
        configure.arg(format!("-DCMAKE_PREFIX_PATH={prefix_path}"));
    }
    if let Some(generator) = env_non_empty("CMAKE_GENERATOR") {
        configure.arg("-G").arg(generator);
    }
    run_checked(&mut configure, "cmake configure")?;

    let jobs = std::thread::available_parallelism()
        .map_or(2, NonZeroUsize::get)
        .to_string();
    run_checked(
        Command::new(&cmake_bin)
            .arg("--build")
            .arg(&build_dir)
            .args(["--config", "Release", "--parallel", &jobs]),
        "cmake build",
    )?;
    run_checked(
        Command::new(&cmake_bin)
            .arg("--install")
            .arg(&build_dir)
            .args(["--config", "Release", "--prefix"])
            .arg(&install_dir),
        "cmake install",
    )?;

    let lib_dir = install_dir.join("lib");
    let link_name = detect_link_name(&lib_dir, &cfg.target_os);
    let runtime_dir = if cfg.target_os == "windows" {
        install_dir.join("bin")
    } else {
        lib_dir.clone()
    };

    Ok(VendoredBuild {
        include_dir: install_dir.join("include"),
        lib_dirs: vec![lib_dir],
        runtime_dir: Some(runtime_dir),
        link_name,
        link_kind: LinkKind::Dynamic,
        route: if cfg.target_os == "windows" {
            "B-cmake"
        } else {
            "L1-submodule"
        },
        extra_libs: Vec::new(),
    })
}

/// Route C: compiles the vendored LibRaw C++ sources directly using `cc::Build`.
///
/// Always emits a **static archive** (`raw_static`): `cc::Build` only drives the compiler and
/// static archiver (`lib.exe` / `ar`), never a DLL link step. On Windows this requires
/// `LIBRAW_NODLL` and therefore cannot satisfy the LGPL-2.1 dynamic DLL requirement without a
/// separate link tool; use Route B (`build_cmake`) for Windows DLL builds.
///
/// # Errors
/// Returns an error if `third_party/libraw` or `CMakeLists.txt` is missing, or if compilation
/// fails.
pub fn build_cc(cfg: &VendoredConfig) -> Result<VendoredBuild, String> {
    if !cfg.third_party_dir.join("libraw/libraw.h").exists() {
        return Err(format!(
            "literaw-raw-sys: missing libraw/libraw.h under {}; run \
             `git submodule update --init third_party/libraw`",
            cfg.third_party_dir.display()
        ));
    }

    let cmake_lists = cfg.repo_root.join("tools/libraw-cmake/CMakeLists.txt");
    let sources = parse_cmake_sources(&cmake_lists)?;

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .include(&cfg.third_party_dir)
        .warnings(false);

    // Optional external include directories (e.g. vcpkg include dir for zlib/jpeg on Windows).
    if let Some(extra_inc) = env_non_empty("LIBRAW_EXTRA_INCLUDE") {
        for dir in env::split_paths(&extra_inc) {
            build.include(dir);
        }
    }

    // Never define USE_RAWSPEED / USE_DNGSDK / USE_GPLPACK2 / USE_GPLPACK3 / USE_JASPER
    // or OpenMP flags (Constitution 8.2, REQ-F01-08, contracts/raw-sys-build.md §4).
    if cfg.use_zlib {
        build.define("USE_ZLIB", None);
    }
    if cfg.use_jpeg {
        build.define("USE_JPEG", None);
    }

    if cfg.target_os == "windows" {
        // cc::Build emits a static .lib archive, never a DLL; LIBRAW_NODLL strips __declspec(dllimport/export).
        build
            .define("LIBRAW_NODLL", None)
            .define("_CRT_SECURE_NO_WARNINGS", None)
            .flag_if_supported("/EHsc");
    } else {
        build.flag("-std=c++11").flag("-pthread").pic(true);
    }

    for rel_path in &sources {
        build.file(cfg.third_party_dir.join(rel_path));
    }

    build
        .try_compile("raw_static")
        .map_err(|e| format!("literaw-raw-sys: cc::Build failed: {e}"))?;

    let mut extra_libs = Vec::new();
    if cfg.target_os == "windows" {
        extra_libs.push("ws2_32");
    } else {
        if cfg.use_zlib {
            extra_libs.push("dylib=z");
        }
        if cfg.use_jpeg {
            extra_libs.push("dylib=jpeg");
        }
    }

    Ok(VendoredBuild {
        include_dir: cfg.third_party_dir.clone(),
        lib_dirs: Vec::new(),
        runtime_dir: None,
        link_name: "raw_static".to_string(),
        link_kind: LinkKind::Static,
        route: "C-cc",
        extra_libs,
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    // TC-INT-SPKRAW-003 (source-list & pinned-header invariants)
    #[test]
    fn cmake_source_list_matches_pinned_libraw_and_excludes_forbidden_components() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cmake_lists = repo_root.join("tools/libraw-cmake/CMakeLists.txt");
        let sources = parse_cmake_sources(&cmake_lists).expect("parse LIBRAW_SOURCES");
        assert_eq!(sources.len(), 79, "LibRaw 0.22.3 Makefile.am has 79 files");
        for rel in &sources {
            assert!(
                rel.starts_with("src/")
                    && Path::new(rel)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("cpp")),
                "unexpected source entry: {rel}"
            );
            assert!(
                !rel.contains("RawSpeed") && !rel.contains("GoPro") && !rel.contains("gpl"),
                "disallowed component in source list: {rel}"
            );
        }
    }

    // TC-INT-SPKRAW-003 (header version check against pinned tag 0.22.3)
    #[test]
    fn header_version_matches_pinned_tag() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let third_party = repo_root.join("third_party/libraw");
        if third_party.join("libraw/libraw_version.h").exists() {
            let version = read_header_version(&third_party).expect("read libraw_version.h");
            assert_eq!(version, PINNED_LIBRAW_VERSION);
        }
    }
}

/// True when `build_dir/CMakeCache.txt` was configured for a different source directory.
fn stale_cmake_cache(build_dir: &Path, cmake_src: &Path) -> bool {
    let Ok(cache) = std::fs::read_to_string(build_dir.join("CMakeCache.txt")) else {
        return false;
    };
    cache
        .lines()
        .find_map(|l| l.strip_prefix("CMAKE_HOME_DIRECTORY:INTERNAL="))
        .is_some_and(|home| Path::new(home) != cmake_src)
}
