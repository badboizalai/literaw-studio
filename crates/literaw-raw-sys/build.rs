//! Build script for `literaw-raw-sys` (SPEC-F01 T-F01-04, `contracts/raw-sys-build.md` §1–6).
//!
//! Detection order (§2): `LIBRAW_PREBUILT` → `LIBRAW_DIR` → `LIBRAW_NO_VENDOR=1` (pkg-config) →
//! vendored `third_party/libraw` (`LIBRAW_VENDOR_MODE=cmake` default | `cc`). Panics carry
//! actionable messages (allowed in build scripts, §2).

#[allow(dead_code)]
#[path = "build/vendored.rs"]
mod vendored;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use vendored::{LinkKind, PINNED_LIBRAW_VERSION, VendoredBuild, VendoredConfig};

/// Every variable that changes the outcome (§1 plus the knobs read by `build/vendored.rs`).
const ENV_VARS: &[&str] = &[
    "LIBRAW_PREBUILT",
    "LIBRAW_DIR",
    "LIBRAW_NO_VENDOR",
    "LIBRAW_VENDOR_MODE",
    "LIBRAW_LINK_NAME",
    "LIBRAW_REGEN_BINDINGS",
    "LIBRAW_NO_EXTERNAL",
    "LIBRAW_EXTRA_INCLUDE",
    "LIBCLANG_PATH",
    "BINDGEN_EXTRA_CLANG_ARGS",
    "CMAKE",
    "CMAKE_GENERATOR",
    "CMAKE_PREFIX_PATH",
    "CMAKE_TOOLCHAIN_FILE",
];

fn var(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.is_empty())
}

fn cargo_env(key: &str) -> String {
    env::var(key).unwrap_or_else(|_| panic!("literaw-raw-sys: cargo did not set {key}"))
}

fn main() {
    for v in ENV_VARS {
        println!("cargo:rerun-if-env-changed={v}");
    }
    for p in ["build.rs", "build/vendored.rs", "wrapper.h", "src/bindings"] {
        println!("cargo:rerun-if-changed={p}");
    }

    let manifest = PathBuf::from(cargo_env("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(cargo_env("OUT_DIR"));
    let target = cargo_env("TARGET");
    let target_os = cargo_env("CARGO_CFG_TARGET_OS");
    let third_party = manifest.join("../../third_party/libraw");
    let (found, source) = locate(&manifest, &out_dir, &target, &target_os);

    let header_version = vendored::read_header_version(&found.include_dir)
        .unwrap_or_else(|e| panic!("literaw-raw-sys: {e}"));
    let link = match found.link_kind {
        LinkKind::Dynamic => "dynamic",
        LinkKind::Static => "static",
    };
    println!(
        "cargo:warning=literaw-raw-sys: using {source} (route {}, {link} {}, LibRaw {header_version})",
        found.route, found.link_name
    );
    if header_version != PINNED_LIBRAW_VERSION {
        println!(
            "cargo:warning=literaw-raw-sys: LibRaw {header_version} differs from pinned \
             {PINNED_LIBRAW_VERSION}; excluded from Win/Linux comparison (REQ-F01-11)"
        );
    }
    if target_os == "windows" && found.link_kind == LinkKind::Static {
        println!(
            "cargo:warning=literaw-raw-sys: static LibRaw on Windows is for spike measurement \
             only; shipping requires the DLL (ADR-004, contract §3)"
        );
    }

    let bindings = select_bindings(&manifest, &out_dir, &target, &found, &header_version);

    for dir in &found.lib_dirs {
        println!("cargo:rustc-link-search=native={}", dir.display());
    }
    println!(
        "cargo:rustc-link-lib={}={}",
        found.link_kind.as_cargo_kind(),
        found.link_name
    );
    for lib in &found.extra_libs {
        println!("cargo:rustc-link-lib={lib}");
    }
    if let Some(rt) = &found.runtime_dir {
        if target_os == "windows" {
            // The DLL is never copied (contract §3); tests/examples need it on PATH.
            println!(
                "cargo:warning=literaw-raw-sys: add {} to PATH to run tests/examples",
                rt.display()
            );
        } else {
            // Dev convenience for this crate's tests/examples only; never shipped.
            println!("cargo:rustc-link-arg=-Wl,-rpath,{}", rt.display());
        }
    }

    let source_sha = if source.starts_with("vendored") {
        git_head(&third_party)
    } else {
        String::new()
    };
    println!("cargo:rustc-env=LITERAW_BINDINGS={}", bindings.display());
    println!("cargo:rustc-env=LITERAW_RAW_ROUTE={}", found.route);
    println!("cargo:rustc-env=LITERAW_RAW_LINK={link}");
    println!("cargo:rustc-env=LITERAW_RAW_LINK_NAME={}", found.link_name);
    println!("cargo:rustc-env=LITERAW_RAW_HEADER_VERSION={header_version}");
    println!("cargo:rustc-env=LITERAW_RAW_PINNED_VERSION={PINNED_LIBRAW_VERSION}");
    println!("cargo:rustc-env=LITERAW_RAW_SOURCE_SHA={source_sha}");
}

/// Detection order, contract §2. Returns the located LibRaw and a description for the warning.
fn locate(
    manifest: &Path,
    out_dir: &Path,
    target: &str,
    target_os: &str,
) -> (VendoredBuild, String) {
    let repo_root = manifest.join("../..");
    let third_party = repo_root.join("third_party/libraw");
    if let Some(dir) = var("LIBRAW_PREBUILT") {
        let found = from_dir(
            Path::new(&dir),
            "LIBRAW_PREBUILT",
            target_os,
            |_| "D2-xwin-prebuilt",
        );
        (found, format!("LIBRAW_PREBUILT={dir}"))
    } else if let Some(dir) = var("LIBRAW_DIR") {
        let found = from_dir(Path::new(&dir), "LIBRAW_DIR", target_os, |link| {
            match (target_os, link) {
                ("windows", "libraw") => "B-cmake",
                ("windows", _) => "A-vcpkg",
                _ => "L1-submodule",
            }
        });
        (found, format!("LIBRAW_DIR={dir}"))
    } else if var("LIBRAW_NO_VENDOR").as_deref() == Some("1") {
        (from_pkg_config(), "system pkg-config libraw".to_string())
    } else if cfg!(feature = "vendored") {
        let cfg = VendoredConfig::from_env(
            repo_root,
            third_party,
            out_dir.to_path_buf(),
            target_os.to_string(),
            cargo_env("HOST"),
            target.to_string(),
        );
        let mode = var("LIBRAW_VENDOR_MODE").unwrap_or_else(|| "cmake".to_string());
        let built = match mode.as_str() {
            "cmake" => vendored::build_cmake(&cfg),
            "cc" => vendored::build_cc(&cfg),
            other => Err(format!(
                "literaw-raw-sys: unknown LIBRAW_VENDOR_MODE={other} (cmake|cc)"
            )),
        };
        let found = built.unwrap_or_else(|e| panic!("{e}"));
        (found, format!("vendored third_party/libraw ({mode})"))
    } else {
        panic!(
            "literaw-raw-sys: no LibRaw found. Set LIBRAW_DIR / LIBRAW_PREBUILT=<dir with bin, lib, \
             include>, LIBRAW_NO_VENDOR=1 (Linux, pkg-config libraw), or enable feature `vendored` \
             with `git submodule update --init third_party/libraw`."
        );
    }
}

/// `LIBRAW_PREBUILT` / `LIBRAW_DIR` layout: `include/libraw/*.h`, `lib/`, `bin/` (Windows DLLs).
fn from_dir(
    root: &Path,
    what: &str,
    target_os: &str,
    route: impl Fn(&str) -> &'static str,
) -> VendoredBuild {
    let include_dir = root.join("include");
    assert!(
        include_dir.join("libraw/libraw.h").exists(),
        "literaw-raw-sys: {what}={} has no include/libraw/libraw.h",
        root.display()
    );
    let lib_dir = root.join("lib");
    let link_name = vendored::detect_link_name(&lib_dir, target_os);
    VendoredBuild {
        include_dir,
        runtime_dir: Some(root.join(if target_os == "windows" { "bin" } else { "lib" })),
        route: route(&link_name),
        lib_dirs: vec![lib_dir],
        link_name,
        link_kind: LinkKind::Dynamic,
        extra_libs: Vec::new(),
    }
}

fn from_pkg_config() -> VendoredBuild {
    let query = |arg: &str| -> String {
        let out = Command::new("pkg-config")
            .args([arg, "libraw"])
            .output()
            .unwrap_or_else(|e| {
                panic!(
                    "literaw-raw-sys: cannot run pkg-config (install pkg-config libraw-dev): {e}"
                )
            });
        assert!(
            out.status.success(),
            "literaw-raw-sys: `pkg-config libraw` failed (install libraw-dev): {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let lib_dir = PathBuf::from(query("--variable=libdir"));
    VendoredBuild {
        include_dir: PathBuf::from(query("--variable=includedir")),
        lib_dirs: vec![lib_dir],
        runtime_dir: None,
        link_name: "raw".to_string(),
        link_kind: LinkKind::Dynamic,
        route: "L2-system",
        extra_libs: Vec::new(),
    }
}

fn git_head(repo: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Q4: use the committed `src/bindings/<target>.rs` when its first line matches the header
/// version; otherwise (or with `LIBRAW_REGEN_BINDINGS=1`) run bindgen.
fn select_bindings(
    manifest: &Path,
    out_dir: &Path,
    target: &str,
    found: &VendoredBuild,
    header_version: &str,
) -> PathBuf {
    let committed = manifest.join(format!("src/bindings/{target}.rs"));
    let marker = format!("// libraw-version: {header_version}");
    let committed_ok = fs::read_to_string(&committed)
        .is_ok_and(|text| text.lines().next() == Some(marker.as_str()));
    if committed_ok && var("LIBRAW_REGEN_BINDINGS").as_deref() != Some("1") {
        // Copy into OUT_DIR: a shared CARGO_TARGET_DIR (several worktrees) reuses this build
        // script output, so an absolute path into one worktree breaks once it is removed.
        let copy = out_dir.join("bindings.rs");
        if let Err(e) = fs::copy(&committed, &copy) {
            panic!(
                "literaw-raw-sys: copy {} to OUT_DIR: {e}",
                committed.display()
            );
        }
        return copy;
    }
    regen_bindings(out_dir, target, found, &marker, &committed)
}

#[cfg(not(feature = "regen-bindings"))]
fn regen_bindings(
    _: &Path,
    target: &str,
    _: &VendoredBuild,
    marker: &str,
    committed: &Path,
) -> PathBuf {
    panic!(
        "literaw-raw-sys: {} is missing or not `{marker}` for target {target}; build with \
         `--features regen-bindings` (needs libclang, LIBCLANG_PATH)",
        committed.display()
    );
}

#[cfg(feature = "regen-bindings")]
fn regen_bindings(
    out_dir: &Path,
    target: &str,
    found: &VendoredBuild,
    marker: &str,
    committed: &Path,
) -> PathBuf {
    // contracts/raw-sys-build.md §5. wrapper.h is parsed as C, so no C++ internals to blocklist.
    let bindings = bindgen::Builder::default()
        .header("wrapper.h")
        .clang_arg(format!("-I{}", found.include_dir.display()))
        .allowlist_function("libraw_.*")
        .allowlist_type("libraw_.*")
        .allowlist_var("LIBRAW_.*")
        .layout_tests(true)
        .derive_default(true)
        .size_t_is_usize(true)
        .generate_comments(false)
        .generate()
        .unwrap_or_else(|e| panic!("literaw-raw-sys: bindgen failed: {e}"));
    let out = out_dir.join("bindings.rs");
    let body = format!(
        "{marker}\n// @generated by bindgen for {target}; do not edit. Regenerate: \
         LIBRAW_REGEN_BINDINGS=1 cargo build -p literaw-raw-sys --features regen-bindings\n{bindings}"
    );
    fs::write(&out, body).unwrap_or_else(|e| panic!("write {}: {e}", out.display()));
    println!(
        "cargo:warning=literaw-raw-sys: bindings regenerated at {}; copy to {} to commit (Q4)",
        out.display(),
        committed.display()
    );
    out
}
