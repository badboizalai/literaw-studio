//! SPEC-D01 T-D01-01 & T-D01-02: the installer's file manifest, runtime staging, and NSIS guards.

#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use sha2::{Digest, Sha256};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn read(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

fn json(path: &str) -> Value {
    serde_json::from_str(&read(path)).expect(path)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn find_powershell() -> Option<&'static str> {
    ["pwsh", "powershell.exe", "powershell"]
        .into_iter()
        .find(|&bin| {
            Command::new(bin)
                .args([
                    "-NoProfile",
                    "-Command",
                    "$PSVersionTable.PSVersion.ToString()",
                ])
                .output()
                .is_ok_and(|o| o.status.success())
        })
}

// TC-INT-PKG-002
#[test]
fn manifest_matches_schema_and_lists_required_files() {
    let schema = json("../../packaging/bundle-manifest.schema.json");
    let manifest = json("../../packaging/bundle-manifest.json");
    let validator = jsonschema::validator_for(&schema).expect("schema compiles");
    let errors: Vec<String> = validator
        .iter_errors(&manifest)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");

    let files = manifest["files"].as_array().expect("files");
    let paths: Vec<&str> = files.iter().filter_map(|f| f["path"].as_str()).collect();
    // REQ-D01-04 + T-D01-02 (msvcp140_1.dll is imported by onnxruntime.dll 1.24.4)
    for required in [
        "literaw-studio.exe",
        "libraw.dll",
        "libz.dll",
        "jpeg62.dll",
        "turbojpeg.dll",
        "spng.dll",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
        "msvcp140.dll",
        "msvcp140_1.dll",
        "ort/onnxruntime.dll",
        "ort/DirectML.dll",
        "lensfun/*",
        "presets/*",
        "samples/*",
        "resources/models/models.lock.json",
        "licenses/*",
    ] {
        assert!(paths.contains(&required), "manifest lacks {required}");
    }

    // Every dll-dynamic entry must carry a concrete, non-zero 64-hex SHA-256 pin (T-D01-02).
    let zero_pin = "0".repeat(64);
    for file in files.iter().filter(|f| f["kind"] == "dll-dynamic") {
        let pin = file["sha256_pin"]
            .as_str()
            .unwrap_or_else(|| panic!("{} must have a non-null sha256_pin", file["path"]));
        assert_eq!(pin.len(), 64, "pin length for {}", file["path"]);
        assert_ne!(pin, zero_pin, "all-zero pin for {}", file["path"]);
    }

    // A dynamically loaded DLL without a pin field must be rejected.
    let mut unpinned = manifest.clone();
    for file in unpinned["files"].as_array_mut().expect("files") {
        if file["kind"] == "dll-dynamic" {
            file.as_object_mut().expect("entry").remove("sha256_pin");
        }
    }
    assert!(!validator.is_valid(&unpinned));

    // A null or all-zero sha256_pin on a dll-dynamic entry must also be rejected.
    let mut null_pin = manifest.clone();
    for file in null_pin["files"].as_array_mut().expect("files") {
        if file["kind"] == "dll-dynamic" {
            file["sha256_pin"] = Value::Null;
        }
    }
    assert!(!validator.is_valid(&null_pin));

    let mut zeroes_pin = manifest.clone();
    for file in zeroes_pin["files"].as_array_mut().expect("files") {
        if file["kind"] == "dll-dynamic" {
            file["sha256_pin"] = Value::String(zero_pin.clone());
        }
    }
    assert!(!validator.is_valid(&zeroes_pin));
}

// TC-INT-PKG-002
#[test]
fn release_config_maps_manifest_resources_and_gitignore_excludes_staged_runtime() {
    let manifest = json("../../packaging/bundle-manifest.json");
    let release_cfg = json("tauri.release.conf.json");
    let resources = release_cfg["bundle"]["resources"]
        .as_object()
        .expect("tauri.release.conf.json must define bundle.resources");
    let targets: Vec<&str> = resources.values().filter_map(Value::as_str).collect();

    for entry in manifest["files"].as_array().expect("files") {
        let variants = entry["variants"].as_array().expect("variants");
        if !variants.iter().any(|v| v == "setup") {
            continue;
        }
        let path = entry["path"].as_str().expect("path");
        let kind = entry["kind"].as_str().expect("kind");
        match kind {
            "dll-import" | "data-file" => {
                assert!(
                    targets.contains(&path),
                    "tauri.release.conf.json missing resource target {path}"
                );
            }
            "dll-dynamic" => {
                let dir = format!("{}/", path.rsplit_once('/').expect("ort/ subdir").0);
                assert!(
                    targets.contains(&path) || targets.contains(&dir.as_str()),
                    "tauri.release.conf.json missing resource target {path} or {dir}"
                );
            }
            "data-dir" => {
                let dir = format!("{}/", path.trim_end_matches("/*"));
                assert!(
                    targets.contains(&dir.as_str()),
                    "tauri.release.conf.json missing data-dir target {dir}"
                );
            }
            _ => {}
        }
    }

    let gitignore = read("../../.gitignore");
    for ignored in [
        "crates/literaw-app/resources/runtime/",
        "crates/literaw-app/resources/licenses/",
        "crates/literaw-app/resources/presets/",
    ] {
        assert!(
            gitignore.lines().any(|l| l.trim() == ignored),
            ".gitignore missing {ignored}"
        );
    }
}

struct StageFixture {
    tmp: tempfile::TempDir,
    libraw_dir: PathBuf,
    codec_bin: PathBuf,
    crt_dir: PathBuf,
    ort_dir: PathBuf,
    presets_dir: PathBuf,
    notices_dir: PathBuf,
    base_manifest: Value,
}

impl StageFixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().expect("tempdir");
        let p = tmp.path();
        let libraw_dir = p.join("libraw");
        let codec_bin = p.join("codec_bin");
        let crt_dir = p.join("crt");
        let ort_dir = p.join("ort");
        let presets_dir = p.join("presets");
        let notices_dir = p.join("notices");
        for dir in [
            libraw_dir.join("bin"),
            codec_bin.clone(),
            crt_dir.clone(),
            ort_dir.clone(),
            presets_dir.clone(),
            notices_dir.join("texts"),
            notices_dir.join("LibRaw"),
        ] {
            std::fs::create_dir_all(dir).expect("mkdir fixture");
        }

        std::fs::write(libraw_dir.join("bin/libraw.dll"), b"fixture-libraw").expect("libraw");
        for dll in ["libz.dll", "jpeg62.dll", "turbojpeg.dll", "spng.dll"] {
            std::fs::write(codec_bin.join(dll), format!("fixture-{dll}")).expect("codec");
        }
        for dll in [
            "vcruntime140.dll",
            "vcruntime140_1.dll",
            "msvcp140.dll",
            "msvcp140_1.dll",
        ] {
            std::fs::write(crt_dir.join(dll), format!("fixture-{dll}")).expect("crt");
        }
        let ort_bytes = b"fixture-onnxruntime-1.24.4";
        let dml_bytes = b"fixture-directml-1.15.4";
        std::fs::write(ort_dir.join("onnxruntime.dll"), ort_bytes).expect("ort");
        std::fs::write(ort_dir.join("DirectML.dll"), dml_bytes).expect("dml");
        std::fs::write(presets_dir.join(".gitkeep"), b"").expect("presets");
        std::fs::write(
            notices_dir.join("THIRD_PARTY_NOTICES.html"),
            b"<html></html>",
        )
        .expect("html");
        std::fs::write(notices_dir.join("THIRD_PARTY_NOTICES.txt"), b"notices").expect("txt");
        std::fs::write(notices_dir.join("notices.json"), b"{}").expect("json");
        std::fs::write(notices_dir.join("texts/MIT.txt"), b"MIT").expect("mit");
        std::fs::write(notices_dir.join("LibRaw/SOURCE-OFFER.txt"), b"offer").expect("offer");
        std::fs::write(notices_dir.join("LibRaw/REPLACE_DLL.md"), b"replace").expect("replace");

        let mut base_manifest = json("../../packaging/bundle-manifest.json");
        for file in base_manifest["files"].as_array_mut().expect("files") {
            match file["path"].as_str() {
                Some("ort/onnxruntime.dll") => {
                    file["sha256_pin"] = Value::String(sha256_hex(ort_bytes));
                }
                Some("ort/DirectML.dll") => {
                    file["sha256_pin"] = Value::String(sha256_hex(dml_bytes));
                }
                _ => {}
            }
        }
        Self {
            tmp,
            libraw_dir,
            codec_bin,
            crt_dir,
            ort_dir,
            presets_dir,
            notices_dir,
            base_manifest,
        }
    }

    fn run(
        &self,
        ps: &str,
        script: &Path,
        manifest: &Path,
        out: &Path,
        codec: &Path,
    ) -> std::process::Output {
        Command::new(ps)
            .current_dir(repo_root())
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                script.to_str().expect("script"),
                "-Manifest",
                manifest.to_str().expect("manifest"),
                "-LibRawDir",
                self.libraw_dir.to_str().expect("libraw"),
                "-CodecBin",
                codec.to_str().expect("codec"),
                "-CrtDir",
                self.crt_dir.to_str().expect("crt"),
                "-OrtDir",
                self.ort_dir.to_str().expect("ort"),
                "-PresetsDir",
                self.presets_dir.to_str().expect("presets"),
                "-NoticesDir",
                self.notices_dir.to_str().expect("notices"),
                "-OutDir",
                out.to_str().expect("out"),
                "-SkipDepCheck",
            ])
            .output()
            .expect("invoke stage-runtime.ps1")
    }
}

// TC-INT-PKG-002
#[test]
fn stage_runtime_rejects_missing_jpeg62_and_missing_or_wrong_ort_pin() {
    let script = repo_root().join("scripts/stage-runtime.ps1");
    assert!(script.is_file(), "missing {}", script.display());

    let Some(ps) = find_powershell() else {
        return;
    };

    let fx = StageFixture::new();
    let root = fx.tmp.path();

    // 1. Happy path succeeds and writes stage-hashes.json.
    let ok_manifest = root.join("manifest-ok.json");
    std::fs::write(
        &ok_manifest,
        serde_json::to_string_pretty(&fx.base_manifest).expect("json"),
    )
    .expect("write ok manifest");
    let out_ok = root.join("out-ok");
    let res = fx.run(ps, &script, &ok_manifest, &out_ok, &fx.codec_bin);
    assert!(
        res.status.success(),
        "happy path failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&res.stdout),
        String::from_utf8_lossy(&res.stderr)
    );
    assert!(out_ok.join("runtime/jpeg62.dll").is_file());
    assert!(out_ok.join("runtime/ort/onnxruntime.dll").is_file());
    assert!(out_ok.join("runtime/stage-hashes.json").is_file());

    // 2. Missing jpeg62.dll -> must fail.
    let codec_no_jpeg = root.join("codec_no_jpeg");
    std::fs::create_dir_all(&codec_no_jpeg).expect("mkdir codec_no_jpeg");
    for dll in ["libz.dll", "turbojpeg.dll", "spng.dll"] {
        std::fs::write(codec_no_jpeg.join(dll), format!("fixture-{dll}")).expect("codec");
    }
    let res_no_jpeg = fx.run(
        ps,
        &script,
        &ok_manifest,
        &root.join("out-no-jpeg"),
        &codec_no_jpeg,
    );
    assert!(
        !res_no_jpeg.status.success(),
        "missing jpeg62.dll must fail"
    );
    let msg = format!(
        "{}{}",
        String::from_utf8_lossy(&res_no_jpeg.stdout),
        String::from_utf8_lossy(&res_no_jpeg.stderr)
    );
    assert!(
        msg.contains("jpeg62.dll"),
        "error must name jpeg62.dll: {msg}"
    );

    // 3. Missing (null) ORT sha256_pin -> must fail.
    let mut null_ort = fx.base_manifest.clone();
    for file in null_ort["files"].as_array_mut().expect("files") {
        if file["path"] == "ort/onnxruntime.dll" {
            file["sha256_pin"] = Value::Null;
        }
    }
    let null_manifest = root.join("manifest-null-ort.json");
    std::fs::write(
        &null_manifest,
        serde_json::to_string_pretty(&null_ort).expect("json"),
    )
    .expect("write null manifest");
    let res_null = fx.run(
        ps,
        &script,
        &null_manifest,
        &root.join("out-null-ort"),
        &fx.codec_bin,
    );
    assert!(!res_null.status.success(), "null ORT pin must fail");

    // 4. Wrong ORT sha256_pin -> must fail.
    let mut bad_ort = fx.base_manifest.clone();
    for file in bad_ort["files"].as_array_mut().expect("files") {
        if file["path"] == "ort/onnxruntime.dll" {
            file["sha256_pin"] = Value::String("f".repeat(64));
        }
    }
    let bad_manifest = root.join("manifest-bad-ort.json");
    std::fs::write(
        &bad_manifest,
        serde_json::to_string_pretty(&bad_ort).expect("json"),
    )
    .expect("write bad manifest");
    let res_bad = fx.run(
        ps,
        &script,
        &bad_manifest,
        &root.join("out-bad-ort"),
        &fx.codec_bin,
    );
    assert!(!res_bad.status.success(), "wrong ORT pin must fail");
    let bad_msg = format!(
        "{}{}",
        String::from_utf8_lossy(&res_bad.stdout),
        String::from_utf8_lossy(&res_bad.stderr)
    );
    assert!(
        bad_msg.contains("onnxruntime.dll"),
        "error must name onnxruntime.dll: {bad_msg}"
    );
}

// REQ-D01-02, REQ-D01-12: static guards so a template re-sync from upstream cannot drop them.
#[test]
fn template_never_elevates_at_start_or_deletes_app_data() {
    let nsi = read("installer/installer.nsi");
    let code: String = nsi
        .lines()
        .filter(|l| !l.trim_start().starts_with(';'))
        .collect::<Vec<_>>()
        .join("\n");
    let multiuser = code.find("!include MultiUser.nsh").expect("MultiUser");
    let user_level = code
        .rfind("RequestExecutionLevel user")
        .expect("user level");
    assert!(user_level > multiuser, "MultiUser would request `highest`");
    for banned in [
        "DELETEAPPDATA",
        "DeleteAppData",
        "RmDir /r",
        "RMDir /r",
        "MULTIUSER_INSTALLMODE_COMMANDLINE",
    ] {
        assert!(!code.contains(banned), "template contains {banned}");
    }
    assert!(code.contains("!include \"{{installer_hooks}}\""));
}
