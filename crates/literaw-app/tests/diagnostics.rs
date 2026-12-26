//! SPEC-F06 T-F06-10: the destination folder of `app_diagnostics_create` comes from the UI.
use literaw_app::commands::diagnostics::create_bundle;
use literaw_app::ipc::error::ErrorCode;
use literaw_telemetry::bundle::BundleInput;
use literaw_telemetry::redact::Redactor;

// TC-INT-LOG-004
#[test]
fn destination_must_be_an_existing_absolute_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = BundleInput {
        logs_dir: dir.path().join("logs"),
        crash_dir: dir.path().join("crash"),
        app_version: "1.0.0".into(),
        system: serde_json::json!({}),
        settings: serde_json::json!({}),
        redactor: Redactor::new([0; 16], None),
        include_minidump: false,
    };
    let file = dir.path().join("file");
    std::fs::write(&file, "keep").expect("write");
    let missing = dir.path().join("missing");
    for bad in [
        ".",
        "",
        file.to_str().expect("utf8"),
        missing.to_str().expect("utf8"),
    ] {
        let err = create_bundle(&input, bad).expect_err(bad);
        assert_eq!(err.code, ErrorCode::InvalidArg, "{bad}");
    }
    let name = create_bundle(&input, dir.path().to_str().expect("utf8")).expect("bundle");
    assert!(name.starts_with("literaw-diagnostics-"), "{name}");
    assert!(dir.path().join(name).is_file());
}
