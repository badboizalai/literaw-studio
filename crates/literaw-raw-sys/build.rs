//! Build script for `literaw-raw-sys` (SPEC-F01, contracts/raw-sys-build.md).
//!
//! Detection order: `LIBRAW_PREBUILT` -> `LIBRAW_DIR` -> `LIBRAW_NO_VENDOR=1` (pkg-config) -> vendored
//! (`third_party/libraw`, route B cmake by default, route C `cc` with `LIBRAW_VENDOR_MODE=cc`).
//! Panics are allowed in build scripts and carry actionable messages.
#![allow(
    clippy::too_many_lines,
    clippy::manual_assert,
    clippy::collapsible_if,
    clippy::too_many_arguments
)]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Pinned LibRaw release (git tag `0.22.3`, commit cf02d66e...).
const PINNED_VERSION: &str = "0.22.3";

const ENV_VARS: &[&str] = &[
    "LIBRAW_PREBUILT",
    "LIBRAW_DIR",
    "LIBRAW_NO_VENDOR",
    "LIBRAW_VENDOR_MODE",
    "LIBRAW_LINK_NAME",
    "LIBRAW_REGEN_BINDINGS",
    "LIBRAW_UPDATE_COMMITTED",
    "LIBRAW_ROUTE",
    "LIBRAW_NO_EXTERNAL",
    "LIBCLANG_PATH",
];

struct Found {
    /// Directory that contains `libraw/libraw.h`.
    include: PathBuf,
    lib_dirs: Vec<PathBuf>,
    link_name: String,
    /// `dylib` or `static`.
    kind: &'static str,
    /// Human description of the chosen source.
    source: String,
    /// Route label from the decode-report schema enum.
    route: String,
    /// Directory holding the runtime shared library (for rpath on unix).
    runtime_dir: Option<PathBuf>,
    extra_libs: Vec<&'static str>,
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}

fn main() {
    for v in ENV_VARS {
        println!("cargo:rerun-if-env-changed={v}");
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=wrapper.h");
    println!("cargo:rerun-if-changed=src/bindings");
    println!("cargo:rerun-if-changed=../../tools/libraw-cmake");

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());
    let target = env::var("TARGET").unwrap_or_default();
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let host = env::var("HOST").unwrap_or_default();
    let repo_root = manifest.join("../..");
    let third_party = repo_root.join("third_party/libraw");

    let (found, build_mode) = if let Some(dir) = var("LIBRAW_PREBUILT") {
        let route = if target_os == "windows" && host != target {
            "D2-xwin-prebuilt"
        } else {
            "A-vcpkg"
        };
        (
            from_dir(Path::new(&dir), "LIBRAW_PREBUILT", route, &target_os),
            "prebuilt",
        )
    } else if let Some(dir) = var("LIBRAW_DIR") {
        let route = var("LIBRAW_ROUTE").unwrap_or_else(|| "A-vcpkg".into());
        (
            from_dir(Path::new(&dir), "LIBRAW_DIR", &route, &target_os),
            "dir",
        )
    } else if var("LIBRAW_NO_VENDOR").as_deref() == Some("1") {
        (from_pkg_config(), "system")
    } else {
        if !cfg!(feature = "vendored") {
            panic!(
                "literaw-raw-sys: feature `vendored` is off and no LIBRAW_PREBUILT/LIBRAW_DIR/LIBRAW_NO_VENDOR set"
            );
        }
        if !third_party.join("libraw/libraw.h").exists() {
            panic!(
                "literaw-raw-sys: third_party/libraw is empty. Run `git submodule update --init third_party/libraw` \
                 or set LIBRAW_DIR / LIBRAW_PREBUILT / LIBRAW_NO_VENDOR=1."
            );
        }
        match var("LIBRAW_VENDOR_MODE").as_deref().unwrap_or("cmake") {
            "cmake" => (
                build_cmake(
                    &repo_root,
                    &third_party,
                    &out_dir,
                    &target_os,
                    &host,
                    &target,
                ),
                "cmake",
            ),
            "cc" => (build_cc(&repo_root, &third_party, &target_os), "cc"),
            other => panic!("literaw-raw-sys: unknown LIBRAW_VENDOR_MODE={other} (cmake|cc)"),
        }
    };

    let header_version = read_header_version(&found.include);
    println!(
        "cargo:warning=literaw-raw-sys: using {} (route {}, link {}, headers LibRaw {header_version})",
        found.source, found.route, found.kind
    );
    if header_version != PINNED_VERSION {
        println!(
            "cargo:warning=literaw-raw-sys: LibRaw {header_version} differs from the pinned {PINNED_VERSION}; \
             results are excluded from Win/Linux comparison (REQ-F01-11)"
        );
    }

    let bindings = select_bindings(&manifest, &out_dir, &target, &found, &header_version);

    for d in &found.lib_dirs {
        println!("cargo:rustc-link-search=native={}", d.display());
    }
    println!("cargo:rustc-link-lib={}={}", found.kind, found.link_name);
    for l in &found.extra_libs {
        println!("cargo:rustc-link-lib={l}");
    }
    if found.kind == "dylib" && target_os != "windows" {
        if let Some(rt) = &found.runtime_dir {
            // Dev convenience only: lets examples find the .so without LD_LIBRARY_PATH. Never shipped.
            println!("cargo:rustc-link-arg=-Wl,-rpath,{}", rt.display());
        }
    }

    println!("cargo:rustc-env=LITERAW_TARGET={target}");
    println!("cargo:rustc-env=LITERAW_BINDINGS={}", bindings.display());
    println!("cargo:rustc-env=LITERAW_RAW_ROUTE={}", found.route);
    println!(
        "cargo:rustc-env=LITERAW_RAW_LINK={}",
        if found.kind == "static" {
            "static"
        } else {
            "dynamic"
        }
    );
    println!("cargo:rustc-env=LITERAW_RAW_LINK_NAME={}", found.link_name);
    println!("cargo:rustc-env=LITERAW_RAW_BUILD_MODE={build_mode}");
    println!("cargo:rustc-env=LITERAW_RAW_HEADER_VERSION={header_version}");
    println!("cargo:rustc-env=LITERAW_RAW_PINNED_VERSION={PINNED_VERSION}");
    println!(
        "cargo:rustc-env=LITERAW_RAW_SOURCE_SHA={}",
        source_sha(&third_party, build_mode)
    );
}

fn source_sha(third_party: &Path, build_mode: &str) -> String {
    if build_mode != "cmake" && build_mode != "cc" {
        return String::new();
    }
    Command::new("git")
        .arg("-C")
        .arg(third_party)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn read_header_version(include: &Path) -> String {
    let p = include.join("libraw/libraw_version.h");
    let text =
        fs::read_to_string(&p).unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()));
    let get = |name: &str| -> String {
        text.lines()
            .find_map(|l| {
                let l = l.trim();
                l.strip_prefix(&format!("#define {name} "))
                    .map(|v| v.trim().to_string())
            })
            .unwrap_or_else(|| panic!("{name} not found in {}", p.display()))
    };
    format!(
        "{}.{}.{}",
        get("LIBRAW_MAJOR_VERSION"),
        get("LIBRAW_MINOR_VERSION"),
        get("LIBRAW_PATCH_VERSION")
    )
}

fn detect_link_name(lib_dir: &Path, target_os: &str) -> String {
    if let Some(n) = var("LIBRAW_LINK_NAME") {
        return n;
    }
    if target_os == "windows" {
        for cand in ["libraw", "raw", "raw_r", "libraw_r"] {
            if lib_dir.join(format!("{cand}.lib")).exists() {
                return cand.into();
            }
        }
        return "libraw".into();
    }
    "raw".into()
}

fn from_dir(root: &Path, what: &str, route: &str, target_os: &str) -> Found {
    let include = root.join("include");
    if !include.join("libraw/libraw.h").exists() {
        panic!(
            "literaw-raw-sys: {what}={} has no include/libraw/libraw.h",
            root.display()
        );
    }
    let lib = root.join("lib");
    let link_name = detect_link_name(&lib, target_os);
    Found {
        include,
        lib_dirs: vec![lib],
        link_name,
        kind: "dylib",
        source: format!("{what}={}", root.display()),
        route: route.into(),
        runtime_dir: Some(root.join(if target_os == "windows" { "bin" } else { "lib" })),
        extra_libs: vec![],
    }
}

fn from_pkg_config() -> Found {
    let pc = |args: &[&str]| -> String {
        let out = Command::new("pkg-config")
            .args(args)
            .arg("libraw")
            .output()
            .unwrap_or_else(|e| panic!("literaw-raw-sys: pkg-config not runnable: {e}"));
        if !out.status.success() {
            panic!(
                "literaw-raw-sys: `pkg-config libraw` failed (install libraw-dev): {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let version = pc(&["--modversion"]);
    let includedir = pc(&["--variable=includedir"]);
    let libdir = pc(&["--variable=libdir"]);
    if version != PINNED_VERSION {
        println!(
            "cargo:warning=literaw-raw-sys: system LibRaw {version} != pinned {PINNED_VERSION} (L2 is excluded from \
             Win/Linux comparison; bindings are regenerated from system headers)"
        );
    }
    Found {
        include: PathBuf::from(includedir),
        lib_dirs: vec![PathBuf::from(&libdir)],
        link_name: "raw".into(),
        kind: "dylib",
        source: format!("system pkg-config libraw {version}"),
        route: "L2-system".into(),
        runtime_dir: None,
        extra_libs: vec![],
    }
}

fn run(cmd: &mut Command, what: &str) {
    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("literaw-raw-sys: cannot run {what}: {e}"));
    if !status.success() {
        panic!("literaw-raw-sys: {what} failed with {status}");
    }
}

fn build_cmake(
    repo_root: &Path,
    third_party: &Path,
    out_dir: &Path,
    target_os: &str,
    host: &str,
    target: &str,
) -> Found {
    if host != target {
        panic!(
            "literaw-raw-sys: cmake vendored mode does not support cross builds (host {host} != target {target}); use LIBRAW_PREBUILT or LIBRAW_VENDOR_MODE=cc"
        );
    }
    let src = repo_root.join("tools/libraw-cmake");
    let build = out_dir.join("cmake-build");
    let prefix = out_dir.join("install");
    run(
        Command::new("cmake")
            .arg("-S")
            .arg(&src)
            .arg("-B")
            .arg(&build)
            .arg(format!("-DLIBRAW_SRC={}", third_party.display()))
            .arg("-DCMAKE_BUILD_TYPE=Release")
            .arg("-DBUILD_SHARED_LIBS=ON")
            .arg("-DLIBRAW_USE_OPENMP=OFF"),
        "cmake configure",
    );
    let jobs = std::thread::available_parallelism()
        .map_or(2, std::num::NonZero::get)
        .to_string();
    run(
        Command::new("cmake")
            .arg("--build")
            .arg(&build)
            .args(["--config", "Release", "-j", &jobs]),
        "cmake build",
    );
    run(
        Command::new("cmake")
            .arg("--install")
            .arg(&build)
            .args(["--config", "Release", "--prefix"])
            .arg(&prefix),
        "cmake install",
    );
    let lib = prefix.join("lib");
    let link_name = detect_link_name(&lib, target_os);
    Found {
        include: prefix.join("include"),
        lib_dirs: vec![lib.clone()],
        link_name,
        kind: "dylib",
        source: format!(
            "vendored third_party/libraw via cmake ({})",
            prefix.display()
        ),
        route: if target_os == "windows" {
            "B-cmake".into()
        } else {
            "L1-submodule".into()
        },
        runtime_dir: Some(if target_os == "windows" {
            prefix.join("bin")
        } else {
            lib
        }),
        extra_libs: vec![],
    }
}

fn build_cc(repo_root: &Path, third_party: &Path, target_os: &str) -> Found {
    let list =
        fs::read_to_string(repo_root.join("tools/libraw-cmake/sources.txt")).unwrap_or_default();
    // LIBRAW_NO_EXTERNAL=1 drops zlib/libjpeg (DNG deflate/lossy unsupported); needed for cross builds without
    // target headers (spike route D1 under cargo-xwin).
    let external = var("LIBRAW_NO_EXTERNAL").as_deref() != Some("1");
    let mut b = cc::Build::new();
    b.cpp(true).include(third_party).warnings(false);
    if external {
        b.define("USE_ZLIB", None).define("USE_JPEG", None);
    }
    if target_os == "windows" {
        // `cc` only produces a static archive: no DLL (LGPL relink story differs, see ADR-011).
        b.define("LIBRAW_NODLL", None)
            .define("_CRT_SECURE_NO_WARNINGS", None)
            .flag_if_supported("/EHsc");
    } else {
        b.flag("-std=c++14").pic(true);
    }
    for f in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
        b.file(third_party.join(f));
    }
    b.compile("raw_static");
    Found {
        include: third_party.to_path_buf(),
        lib_dirs: vec![],
        link_name: "raw_static".into(),
        kind: "static",
        source: "vendored third_party/libraw via cc crate (static)".into(),
        route: "C-cc".into(),
        runtime_dir: None,
        extra_libs: if target_os == "windows" || !external {
            vec![]
        } else {
            vec!["dylib=z", "dylib=jpeg"]
        },
    }
}

fn select_bindings(
    manifest: &Path,
    out_dir: &Path,
    target: &str,
    found: &Found,
    header_version: &str,
) -> PathBuf {
    let committed = manifest.join(format!("src/bindings/{target}.rs"));
    let marker = format!("// libraw-version: {header_version}");
    let committed_ok =
        fs::read_to_string(&committed).is_ok_and(|t| t.lines().next() == Some(marker.as_str()));
    let force = var("LIBRAW_REGEN_BINDINGS").as_deref() == Some("1");
    if committed_ok && !force {
        return committed;
    }
    regen(
        manifest,
        out_dir,
        target,
        found,
        header_version,
        &committed,
        &marker,
        force,
    )
}

#[cfg(not(feature = "regen-bindings"))]
fn regen(
    _: &Path,
    _: &Path,
    target: &str,
    _: &Found,
    header_version: &str,
    committed: &Path,
    _: &str,
    _: bool,
) -> PathBuf {
    panic!(
        "literaw-raw-sys: no committed bindings for target {target} matching LibRaw {header_version} ({}). \
         Build with `--features regen-bindings` (needs libclang).",
        committed.display()
    );
}

#[cfg(feature = "regen-bindings")]
#[allow(clippy::too_many_arguments)]
fn regen(
    manifest: &Path,
    out_dir: &Path,
    target: &str,
    found: &Found,
    header_version: &str,
    committed: &Path,
    marker: &str,
    _force: bool,
) -> PathBuf {
    if var("LIBCLANG_PATH").is_none() {
        // Ubuntu's libclang-dev may not ship an unversioned libclang.so; probe common llvm dirs.
        for v in (14..=21).rev() {
            let d = format!("/usr/lib/llvm-{v}/lib");
            if Path::new(&d).exists() {
                // SAFETY: build scripts are single-threaded at this point.
                unsafe { env::set_var("LIBCLANG_PATH", d) };
                break;
            }
        }
    }
    let bindings = bindgen::Builder::default()
        .header(manifest.join("wrapper.h").to_string_lossy())
        .clang_arg(format!("-I{}", found.include.display()))
        .allowlist_function("libraw_.*")
        .allowlist_type("libraw_.*")
        .allowlist_var("LIBRAW_.*")
        .layout_tests(true)
        .derive_default(true)
        .size_t_is_usize(true)
        .generate_comments(false)
        .generate()
        .unwrap_or_else(|e| panic!("literaw-raw-sys: bindgen failed: {e}"));
    let body = format!(
        "{marker}\n// @generated by bindgen for target {target}; do not edit. Regenerate with LIBRAW_REGEN_BINDINGS=1 LIBRAW_UPDATE_COMMITTED=1 cargo build -p literaw-raw-sys --features regen-bindings\n{bindings}\n"
    );
    let out = out_dir.join("bindings.rs");
    fs::write(&out, &body).unwrap_or_else(|e| panic!("write {}: {e}", out.display()));
    if var("LIBRAW_UPDATE_COMMITTED").as_deref() == Some("1") {
        fs::create_dir_all(committed.parent().unwrap_or(manifest)).ok();
        fs::write(committed, &body)
            .unwrap_or_else(|e| panic!("write {}: {e}", committed.display()));
    }
    let _ = header_version;
    out
}
