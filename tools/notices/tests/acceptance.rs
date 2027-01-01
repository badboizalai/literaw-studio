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
#[ignore = "T-D07-05: release output rendering is pending"]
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
