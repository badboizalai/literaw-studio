//! SPEC-D01 T-D01-01: the installer's file manifest and the guards of the pinned NSIS template.

#![allow(clippy::expect_used)]

use std::path::Path;

use serde_json::Value;

fn read(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

fn json(path: &str) -> Value {
    serde_json::from_str(&read(path)).expect(path)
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
    // REQ-D01-04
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

    // A dynamically loaded DLL without a pin field must be rejected.
    let mut unpinned = manifest.clone();
    for file in unpinned["files"].as_array_mut().expect("files") {
        if file["kind"] == "dll-dynamic" {
            file.as_object_mut().expect("entry").remove("sha256_pin");
        }
    }
    assert!(!validator.is_valid(&unpinned));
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
