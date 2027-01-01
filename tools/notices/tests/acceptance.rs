#![allow(clippy::unwrap_used)]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mini-workspace");

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "notices-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let fixture = Self(path);
        copy_inputs(Path::new(FIXTURE), &fixture.0);
        fixture
    }

    fn replace(&self, file: &str, from: &str, to: &str) {
        let path = self.0.join(file);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{file} is missing {from:?}");
        fs::write(path, text.replace(from, to)).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_notices"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }

    fn output_json(&self, file: &str) -> Value {
        serde_json::from_reader(fs::File::open(self.0.join("output").join(file)).unwrap()).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy_inputs(source: &Path, dest: &Path) {
    fs::create_dir_all(dest).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "variants" {
            continue;
        }
        let target = dest.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_inputs(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assert_violations(output: &Output, expected: &[(&str, &str)]) {
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<_> = stderr
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert_eq!(lines.len(), expected.len(), "{stderr}");
    for (name, reason) in expected {
        assert!(
            lines
                .iter()
                .any(|line| line.contains(name) && line.contains(reason)),
            "missing {name}: {reason}\n{stderr}"
        );
    }
}

// TC-UNIT-SBOM-001
#[test]
fn generate_has_seven_shipped_components_and_excludes_dev_tools() {
    let fixture = Fixture::new();
    assert_success(&fixture.run(&[
        "generate",
        "--fixture",
        ".",
        "--out-dir",
        "output",
        "--version",
        "0.1.0",
    ]));
    let notices = fixture.output_json("notices.json");
    let sbom = fixture.output_json("literaw-studio-0.1.0-windows-x64.cdx.json");
    let notices = notices["components"].as_array().unwrap();
    let components = sbom["components"].as_array().unwrap();
    let shipped = [
        "serde",
        "windows-sys",
        "@floating-ui/dom",
        "svelte",
        "LibRaw",
        "Be Vietnam Pro",
        "mediapipe-face-detector-short",
    ];
    assert_eq!(notices.len(), shipped.len());
    for name in shipped {
        assert_eq!(
            notices.iter().filter(|c| c["name"] == name).count(),
            1,
            "{name}"
        );
        let matches: Vec<_> = components.iter().filter(|c| c["name"] == name).collect();
        assert_eq!(matches.len(), 1, "{name}");
        assert_eq!(matches[0]["scope"], "required", "{name}");
        if name == "serde" {
            assert_eq!(matches[0]["purl"], "pkg:cargo/serde@1.0.230");
        }
    }
    for name in ["cc", "proptest", "vitest"] {
        let matches: Vec<_> = components.iter().filter(|c| c["name"] == name).collect();
        assert_eq!(matches.len(), 1, "{name}");
        assert_eq!(matches[0]["scope"], "excluded", "{name}");
        assert!(notices.iter().all(|c| c["name"] != name), "{name}");
    }
}

const POLICY_VIOLATIONS: [(&str, &str); 4] = [
    ("serde", "GPL-3.0-only"),
    ("@floating-ui/dom", "UNLICENSED"),
    ("Be Vietnam Pro", "spdx"),
    ("mediapipe-face-detector-short", "CC-BY-NC-4.0"),
];

// TC-UNIT-SBOM-002
#[test]
fn check_reports_each_invalid_source_and_accepts_the_clean_fixture() {
    for repaired in std::iter::once(None).chain((0..POLICY_VIOLATIONS.len()).map(Some)) {
        let fixture = Fixture::new();
        if repaired != Some(0) {
            let path = fixture.0.join("cargo-metadata-windows.json");
            let mut metadata: Value =
                serde_json::from_reader(fs::File::open(&path).unwrap()).unwrap();
            let serde = metadata["packages"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|package| package["name"] == "serde")
                .unwrap();
            serde["license"] = Value::from("GPL-3.0-only");
            fs::write(path, serde_json::to_vec_pretty(&metadata).unwrap()).unwrap();
        }
        if repaired != Some(1) {
            fixture.replace(
                "installed_packages/@floating-ui/dom/package.json",
                "\"MIT\"",
                "\"UNLICENSED\"",
            );
        }
        if repaired != Some(2) {
            fixture.replace("THIRD_PARTY.toml", "spdx = \"OFL-1.1\"", "");
        }
        if repaired != Some(3) {
            let path = fixture.0.join("models.lock.json");
            let mut lock: Value = serde_json::from_reader(fs::File::open(&path).unwrap()).unwrap();
            let weights = &mut lock["models"][0]["licenses"]["weights"];
            weights["id"] = Value::from("CC-BY-NC-4.0");
            weights["commercial_ok"] = Value::from("no");
            fs::write(path, serde_json::to_vec_pretty(&lock).unwrap()).unwrap();
        }
        let expected: Vec<_> = POLICY_VIOLATIONS
            .iter()
            .copied()
            .enumerate()
            .filter(|(index, _)| repaired != Some(*index))
            .map(|(_, violation)| violation)
            .collect();
        assert_violations(&fixture.run(&["check", "--fixture", "."]), &expected);
    }
    assert_success(&Fixture::new().run(&["check", "--fixture", "."]));
}

// TC-UNIT-SBOM-003
#[test]
fn manifest_requires_approval_and_records_libraw_dynamic_linking() {
    // Use Python's standard TOML decoder to validate the original fixture as JSON.
    let python = if cfg!(windows) { "python" } else { "python3" };
    let output = Command::new(python)
        .args([
            "-c",
            "import json, sys, tomllib; print(json.dumps(tomllib.loads(sys.stdin.read())))",
        ])
        .stdin(fs::File::open(Path::new(FIXTURE).join("THIRD_PARTY.toml")).unwrap())
        .output()
        .unwrap();
    assert_success(&output);
    let mut manifest: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema = serde_json::from_str(include_str!(
        "../../../specs/features/SPEC-D07-notices-sbom/contracts/third-party.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    validator.validate(&manifest).unwrap();
    let components = manifest["component"].as_array_mut().unwrap();
    let libraw_index = components
        .iter()
        .position(|c| c["name"] == "LibRaw")
        .unwrap();
    let libraw = &mut components[libraw_index];
    assert_eq!(libraw["linking"], "dynamic");
    assert_eq!(libraw["source_offer"], "licenses/LibRaw/SOURCE-OFFER.txt");
    assert!(
        libraw["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| { file["path"] == "libraw.dll" && file["hash_source"] == "signed-stage" })
    );
    libraw
        .as_object_mut()
        .unwrap()
        .remove("approved_by")
        .unwrap();
    let error = validator.validate(&manifest).unwrap_err();
    assert_eq!(
        error.instance_path().to_string(),
        format!("/component/{libraw_index}")
    );
    assert!(error.to_string().contains("approved_by"), "{error}");

    let fixture = Fixture::new();
    fixture.replace("THIRD_PARTY.toml", "approved_by = \"Legal Fixture\"", "");
    assert_violations(
        &fixture.run(&["check", "--fixture", "."]),
        &[("LibRaw", "approved_by")],
    );
}

// TC-UNIT-SBOM-008
#[test]
fn npm_checks_bundled_dev_runtime_as_well_as_production() {
    let fixture = Fixture::new();
    copy_inputs(
        &Path::new(FIXTURE).join("variants/npm-violations"),
        &fixture.0,
    );
    assert_violations(
        &fixture.run(&["check", "--fixture", "."]),
        &[
            ("acme-unlicensed", "UNLICENSED"),
            ("gpl-runtime-helper", "GPL-3.0-only"),
        ],
    );

    let clean = Fixture::new();
    assert_success(&clean.run(&["check", "--fixture", "."]));
}

#[test]
fn commands_report_usage_and_missing_inputs() {
    let fixture = Fixture::new();
    let help = fixture.run(&["--help"]);
    assert_success(&help);
    assert!(String::from_utf8_lossy(&help.stdout).contains("check|generate"));
    assert!(!fixture.run(&["check"]).status.success());
    let output = fixture.run(&["generate"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(fixture.run(&["unknown"]).status.code(), Some(2));
}

// TC-UNIT-SBOM-001
#[test]
fn inventory_merges_sources_and_marks_build_and_dev_dependencies_excluded() {
    let fixture = Fixture::new();
    let output = fixture.run(&["check", "--fixture", ".", "--list"]);
    assert_success(&output);
    let components: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    let shipped = [
        "serde",
        "windows-sys",
        "@floating-ui/dom",
        "svelte",
        "LibRaw",
        "Be Vietnam Pro",
        "mediapipe-face-detector-short",
    ];
    assert_eq!(components.len(), shipped.len() + 3);
    for (names, scope) in [
        (shipped.as_slice(), "required"),
        (&["cc", "proptest", "vitest"], "excluded"),
    ] {
        for name in names {
            let entries: Vec<_> = components.iter().filter(|c| c["name"] == *name).collect();
            assert_eq!(entries.len(), 1, "{name}");
            assert_eq!(entries[0]["scope"], scope, "{name}");
        }
    }
    assert!(
        components
            .iter()
            .any(|c| c["purl"] == "pkg:cargo/serde@1.0.230")
    );
    assert!(
        components
            .iter()
            .any(|c| c["purl"] == "pkg:npm/%40floating-ui/dom@1.8.1")
    );
}

// TC-UNIT-SBOM-008
#[test]
fn npm_rejects_unlocked_bundle_modules_and_missing_license_text() {
    let fixture = Fixture::new();
    fixture.replace(
        "vite-bundle-trace.json",
        "node_modules/svelte/",
        "node_modules/unlocked/",
    );
    assert_violations(
        &fixture.run(&["check", "--fixture", "."]),
        &[("unlocked", "pnpm")],
    );

    let fixture = Fixture::new();
    fs::remove_file(fixture.0.join("installed_packages/svelte/LICENSE.md")).unwrap();
    assert_violations(
        &fixture.run(&["check", "--fixture", "."]),
        &[("svelte", "license text")],
    );
}

// TC-UNIT-SBOM-002
#[test]
fn model_license_check_uses_the_release_gate() {
    let fixture = Fixture::new();
    fixture.replace(
        "models.lock.json",
        "\"dev_only\": false",
        "\"dev_only\": true",
    );
    assert_violations(
        &fixture.run(&["check", "--fixture", "."]),
        &[("mediapipe-face-detector-short", "MODEL_SHIP_NOT_ALLOWED")],
    );
}

// TC-UNIT-SBOM-001
#[test]
fn cargo_inventory_normalizes_legacy_alternative_license() {
    let fixture = Fixture::new();
    fixture.replace(
        "cargo-metadata-windows.json",
        "MIT OR Apache-2.0",
        "MIT/Apache-2.0",
    );
    let output = fixture.run(&["check", "--fixture", ".", "--list"]);
    assert_success(&output);
    let components: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    let serde = components
        .iter()
        .find(|component| component["name"] == "serde")
        .unwrap();
    assert_eq!(serde["licenses"], "MIT OR Apache-2.0");
}

const RELEASE_ARGS: [&str; 7] = [
    "generate",
    "--fixture",
    ".",
    "--out-dir",
    "output",
    "--version",
    "0.1.0",
];

impl Fixture {
    fn generate(&self, epoch: &str, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_notices"))
            .args(RELEASE_ARGS)
            .args(extra)
            .env("SOURCE_DATE_EPOCH", epoch)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }

    fn text(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn write(&self, file: &str, contents: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
}

const SBOM: &str = "literaw-studio-0.1.0-windows-x64.cdx.json";

fn files(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type().unwrap().is_dir() {
            files(&entry.path(), &format!("{name}/"), out);
        } else {
            out.push((name, fs::read(entry.path()).unwrap()));
        }
    }
    out.sort();
}

// TC-INT-SBOM-002
#[test]
fn notices_carry_full_texts_libraw_offer_attribution_and_model_licenses() {
    let fixture = Fixture::new();
    fixture.replace(
        "THIRD_PARTY.toml",
        "\"OFL-1.1\"]",
        "\"OFL-1.1\", \"CC-BY-SA-3.0\"]",
    );
    let manifest = fixture.text("THIRD_PARTY.toml")
        + r#"
[[component]]
name = "lensfun database"
version = "0.3.4"
kind = "data"
spdx = "CC-BY-SA-3.0"
copyright = "Copyright The Lensfun Project <script>alert(1)</script>"
source_url = "https://github.com/lensfun/lensfun"
files = [{ path = "lensfun/**" }]
linking = "data-only"
obligations = ["include-license-text", "attribution"]
approved_by = "Tech Lead Fixture"
approved_on = "2026-12-30"
"#;
    fixture.write("THIRD_PARTY.toml", &manifest);
    fixture.write(
        "licenses/CC-BY-SA-3.0.txt",
        "Attribution-ShareAlike 3.0\r\n",
    );
    assert_success(&fixture.generate("1700000000", &[]));

    let txt = fixture.text("output/THIRD_PARTY_NOTICES.txt");
    for expected in [
        "serde 1.0.230",
        "Copyright 2008-2026 LibRaw LLC",
        "https://github.com/LibRaw/LibRaw/releases/tag/0.22.3",
        "cf02d66eb5c19d4e46df7aee0582e47a4918509a",
        "tools/libraw-cmake/",
        "Replace the DLL",
        "Copyright The Lensfun Project",
        "Attribution-ShareAlike 3.0",
        "MediaPipe Face Detector (Apache-2.0)",
        "code: Apache-2.0",
        "weights: Apache-2.0",
        "dataset: CC-BY-4.0",
    ] {
        assert!(txt.contains(expected), "TXT is missing {expected:?}");
    }
    assert!(!txt.contains('\r'));
    // serde and windows-sys carry the same MIT text: printed once.
    assert!(txt.contains("Used by: serde 1.0.230, windows-sys 0.59.0"));
    assert_eq!(txt.matches("Used by: serde").count(), 1);

    let html = fixture.text("output/THIRD_PARTY_NOTICES.html");
    assert!(
        !html.contains("<script"),
        "HTML must be escaped and JS free"
    );
    assert!(html.contains("&lt;script&gt;"));
    assert!(html.contains("cf02d66eb5c19d4e46df7aee0582e47a4918509a"));

    let notices = fixture.output_json("notices.json");
    let schema: Value = serde_json::from_str(include_str!(
        "../../../specs/features/SPEC-D07-notices-sbom/contracts/notices.schema.json"
    ))
    .unwrap();
    jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap()
        .validate(&notices)
        .unwrap();
    assert_eq!(notices["generated"], "2023-11-14T22:13:20Z");
    for component in notices["components"].as_array().unwrap() {
        let paths = component["text_paths"].as_array().unwrap();
        assert!(!paths.is_empty(), "{component}");
        for path in paths {
            let file = fixture.0.join("output").join(path.as_str().unwrap());
            assert!(!fs::read_to_string(file).unwrap().trim().is_empty());
        }
    }
    let libraw = notices["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "LibRaw")
        .unwrap();
    assert_eq!(libraw["note_key"], "common.licenses.libraw_note");
    for file in ["SOURCE-OFFER.txt", "REPLACE_DLL.md", "LICENSE.LGPL"] {
        assert!(
            fixture.0.join("output/LibRaw").join(file).is_file(),
            "{file}"
        );
    }
}

// TC-INT-SBOM-003
#[test]
fn outputs_are_byte_identical_and_free_of_build_machine_paths() {
    let run = |epoch: &str| {
        let fixture = Fixture::new();
        assert_success(&fixture.generate(epoch, &["--repo-md", "NOTICES.md"]));
        let mut out = Vec::new();
        files(&fixture.0.join("output"), "", &mut out);
        (out, fixture.text("NOTICES.md"))
    };
    let (first, first_md) = run("1700000000");
    let (second, second_md) = run("1700000000");
    assert_eq!(first, second);
    assert_eq!(first_md, second_md);
    for (name, bytes) in &first {
        let text = String::from_utf8_lossy(bytes);
        for banned in [":\\", "/home/", "/Users/", "runneradmin", "notices-"] {
            assert!(!text.contains(banned), "{name} contains {banned:?}");
        }
    }
    // The drift-checked Markdown ignores the release time.
    let (later, later_md) = run("1800000000");
    assert_eq!(first_md, later_md);
    assert_ne!(first, later);
    assert!(!first_md.contains("2023-11-14"));

    for leak in ["/home/builder/x", "C:\\\\agent\\\\x", "runneradmin"] {
        let fixture = Fixture::new();
        fixture.replace(
            "THIRD_PARTY.toml",
            "copyright = \"Copyright 2008-2026 LibRaw LLC\"",
            &format!("copyright = \"{leak}\""),
        );
        let output = fixture.generate("1700000000", &[]);
        assert!(!output.status.success(), "{leak} was published");
        assert!(String::from_utf8_lossy(&output.stderr).contains("build machine path"));
    }
}

// TC-INT-SBOM-005
#[test]
fn sbom_follows_the_profile_and_validates_against_the_pinned_schema() {
    let fixture = Fixture::new();
    // SHA-256 of "abc".
    let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    for file in [
        "payload/literaw-studio.exe",
        "payload/libraw.dll",
        "payload/fonts/BeVietnamPro-Regular.woff2",
        "setup.exe",
    ] {
        fixture.write(file, "abc");
    }
    assert_success(&fixture.generate(
        "1700000000",
        &["--payload", "payload", "--artifact", "setup.exe"],
    ));
    assert_success(&fixture.run(&["validate", &format!("output/{SBOM}")]));

    let sbom = fixture.output_json(SBOM);
    assert_eq!(sbom["bomFormat"], "CycloneDX");
    assert_eq!(sbom["specVersion"], "1.6");
    assert_eq!(sbom["version"], 1);
    // UUIDv5(URL namespace, "https://literaw.example/sbom/windows-x64/0.1.0")
    assert_eq!(
        sbom["serialNumber"],
        "urn:uuid:3e94bad5-98df-5338-a4a1-4f2adb448075"
    );
    assert_eq!(sbom["metadata"]["timestamp"], "2023-11-14T22:13:20Z");
    let app = &sbom["metadata"]["component"];
    assert_eq!(app["purl"], "pkg:generic/literaw-studio@0.1.0");
    assert_eq!(app["bom-ref"], app["purl"]);
    assert_eq!(app["hashes"][0]["content"], digest);

    let components = sbom["components"].as_array().unwrap();
    let named = |name: &str| components.iter().find(|c| c["name"] == name).unwrap();
    let model = named("mediapipe-face-detector-short");
    assert_eq!(model["type"], "machine-learning-model");
    assert_eq!(
        model["components"][0]["hashes"][0]["content"],
        "1".repeat(64)
    );
    assert!(
        model["properties"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "literaw:license.dataset" && p["value"] == "CC-BY-4.0")
    );
    assert_eq!(named("LibRaw")["components"][0]["name"], "libraw.dll");
    assert_eq!(
        named("LibRaw")["components"][0]["hashes"][0]["content"],
        digest
    );
    assert_eq!(named("setup.exe")["hashes"][0]["content"], digest);

    let refs: Vec<_> = components
        .iter()
        .map(|c| c["bom-ref"].as_str().unwrap())
        .chain([app["bom-ref"].as_str().unwrap()])
        .collect();
    let dependencies = sbom["dependencies"].as_array().unwrap();
    for entry in dependencies {
        assert!(refs.contains(&entry["ref"].as_str().unwrap()));
        for dep in entry["dependsOn"].as_array().unwrap() {
            assert!(refs.contains(&dep.as_str().unwrap()), "{dep}");
        }
    }
    let root = dependencies
        .iter()
        .find(|entry| entry["ref"] == app["bom-ref"])
        .unwrap()["dependsOn"]
        .to_string();
    assert!(root.contains("pkg:cargo/serde@1.0.230"));
    assert!(root.contains("pkg:npm/svelte@5.62.0"));

    let checksum = fixture.text(&format!("output/{SBOM}.sha256"));
    assert!(checksum.ends_with(&format!("  {SBOM}\n")) && checksum.len() > 64);

    // A missing shipped binary must not silently lose its hash.
    fs::remove_file(fixture.0.join("payload/libraw.dll")).unwrap();
    let output = fixture.generate("1700000000", &["--payload", "payload"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("libraw.dll"));

    fixture.write(
        "broken.json",
        r#"{"bomFormat":"CycloneDX","specVersion":9}"#,
    );
    assert!(!fixture.run(&["validate", "broken.json"]).status.success());
}
