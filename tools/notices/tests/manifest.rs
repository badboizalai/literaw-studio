#![allow(clippy::unwrap_used)]

use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn load_toml_as_json(path: &std::path::Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    toml::from_str(&text).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

fn normalize_pattern(path: &str) -> String {
    if let Some(prefix) = path.strip_suffix("/**") {
        format!("{prefix}/*")
    } else {
        path.to_owned()
    }
}

// TC-UNIT-SBOM-003
#[test]
fn release_third_party_manifest_matches_schema_and_d01_bundle() {
    let root = repo_root();
    let manifest_path = root.join("third_party/THIRD_PARTY.toml");
    let mut manifest = load_toml_as_json(&manifest_path);

    let schema: Value = serde_json::from_str(include_str!(
        "../../../specs/features/SPEC-D07-notices-sbom/contracts/third-party.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap();
    validator.validate(&manifest).unwrap();

    // Check LibRaw LGPL-2.1 dynamic linking, source_offer, and signed-stage hash_source.
    let components = manifest["component"].as_array().unwrap();
    let libraw_index = components
        .iter()
        .position(|c| c["name"] == "LibRaw")
        .expect("LibRaw component must be declared");
    let libraw = &components[libraw_index];
    assert_eq!(libraw["version"], "0.22.3");
    assert_eq!(libraw["spdx"], "LGPL-2.1-only");
    assert_eq!(libraw["linking"], "dynamic");
    assert_eq!(libraw["source_offer"], "licenses/LibRaw/SOURCE-OFFER.txt");
    assert!(
        libraw["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == "libraw.dll" && f["hash_source"] == "signed-stage"),
        "libraw.dll must use signed-stage"
    );

    // Every SPDX id in policy/components must have a non-empty license text in third_party/licenses/.
    let allow: BTreeSet<String> = manifest["policy"]["allow"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    let mut third_party_paths = BTreeSet::new();
    for comp in components {
        let expr = spdx::Expression::parse(comp["spdx"].as_str().unwrap()).unwrap();
        for req in expr.requirements() {
            let id = req.req.to_string();
            assert!(
                allow.contains(&id),
                "license {id} for {} must be in [policy].allow",
                comp["name"]
            );
            let license_file = root.join("third_party/licenses").join(format!("{id}.txt"));
            let text = fs::read_to_string(&license_file)
                .unwrap_or_else(|e| panic!("missing license text {}: {e}", license_file.display()));
            assert!(
                !text.trim().is_empty(),
                "empty license text {}",
                license_file.display()
            );
        }
        for file in comp["files"].as_array().unwrap() {
            let p = normalize_pattern(file["path"].as_str().unwrap());
            assert!(
                third_party_paths.insert(p.clone()),
                "duplicate third-party path {p}"
            );
        }
    }

    // Check first_party.toml and verify 1:1 coverage with packaging/bundle-manifest.json.
    let first_party = load_toml_as_json(&root.join("third_party/first_party.toml"));
    assert_eq!(first_party["version"], 1);
    let mut first_party_paths = BTreeSet::new();
    for entry in first_party["file"].as_array().unwrap() {
        let p = normalize_pattern(entry["path"].as_str().unwrap());
        assert!(
            first_party_paths.insert(p.clone()),
            "duplicate first-party path {p}"
        );
        assert!(
            !third_party_paths.contains(&p),
            "path {p} must not appear in both THIRD_PARTY.toml and first_party.toml"
        );
    }

    let bundle_manifest: Value = serde_json::from_reader(
        fs::File::open(root.join("packaging/bundle-manifest.json")).unwrap(),
    )
    .unwrap();
    for item in bundle_manifest["files"].as_array().unwrap() {
        let path = normalize_pattern(item["path"].as_str().unwrap());
        let covered = third_party_paths.contains(&path) || first_party_paths.contains(&path);
        assert!(
            covered,
            "D01 bundle file {path} is not covered by THIRD_PARTY.toml or first_party.toml"
        );
    }

    // Removing approved_by must fail schema validation.
    manifest["component"][libraw_index]
        .as_object_mut()
        .unwrap()
        .remove("approved_by")
        .unwrap();
    let err = validator.validate(&manifest).unwrap_err();
    assert!(err.to_string().contains("approved_by"), "{err}");
}

// TC-INT-SBOM-002
#[test]
fn libraw_obligations_and_pinned_license_texts_are_complete() {
    let root = repo_root();

    let source_offer = fs::read_to_string(root.join("third_party/libraw-notices/SOURCE-OFFER.txt"))
        .expect("third_party/libraw-notices/SOURCE-OFFER.txt must exist");
    for needle in [
        "0.22.3",
        "cf02d66eb5c19d4e46df7aee0582e47a4918509a",
        "LGPL-2.1",
        "tools/libraw-cmake",
        "https://github.com/LibRaw/LibRaw",
    ] {
        assert!(
            source_offer.contains(needle),
            "SOURCE-OFFER.txt missing {needle:?}"
        );
    }

    let replace_dll = fs::read_to_string(root.join("third_party/libraw-notices/REPLACE_DLL.md"))
        .expect("third_party/libraw-notices/REPLACE_DLL.md must exist");
    for needle in [
        "libraw.dll",
        "0.22.3",
        "BUILD_SHARED_LIBS=ON",
        "USE_ZLIB=1",
        "USE_JPEG=1",
        "LGPL-2.1",
    ] {
        assert!(
            replace_dll.contains(needle),
            "REPLACE_DLL.md missing {needle:?}"
        );
    }

    // Exact match against pinned upstream license files in repo.
    assert_eq!(
        fs::read_to_string(root.join("third_party/licenses/LGPL-2.1-only.txt")).unwrap(),
        fs::read_to_string(root.join("third_party/libraw/LICENSE.LGPL")).unwrap(),
        "LGPL-2.1-only.txt must match third_party/libraw/LICENSE.LGPL"
    );
    assert_eq!(
        fs::read_to_string(root.join("third_party/licenses/CC-BY-SA-3.0.txt")).unwrap(),
        fs::read_to_string(root.join("resources/lensfun-db/LICENSE.txt")).unwrap(),
        "CC-BY-SA-3.0.txt must match resources/lensfun-db/LICENSE.txt"
    );

    // Lensfun database attribution & share-alike-separate-dir obligation.
    let manifest = load_toml_as_json(&root.join("third_party/THIRD_PARTY.toml"));
    let lensfun = manifest["component"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "lensfun database")
        .expect("lensfun database must be declared");
    assert_eq!(lensfun["spdx"], "CC-BY-SA-3.0");
    assert!(
        lensfun["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "share-alike-separate-dir")
    );
}
