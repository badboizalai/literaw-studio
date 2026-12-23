#![allow(clippy::expect_used)]
//! SPEC-P04 T-P04-14: builtin profiles; `vn_neutral` v0 must equal `camera_matrix` bit-for-bit.
use literaw_app::profiles::store::ProfileStore;

const VN_JSON: &str = include_str!("../../../assets/profiles/vn_neutral.lrprofile.json");

#[test]
fn vn_neutral_v0_equals_camera_matrix() {
    let s = ProfileStore::builtin().expect("builtins valid");
    let cm = s.get("camera_matrix").expect("camera_matrix");
    let vn = s.get("vn_neutral").expect("vn_neutral");
    assert_eq!(vn.matrices, cm.matrices);
    assert_eq!(vn.hsm, cm.hsm);
    assert_eq!(vn.look, cm.look);
    assert_eq!(vn.camera_match, cm.camera_match);
    assert_eq!(vn.base_ev_offset.to_bits(), cm.base_ev_offset.to_bits());
    assert_eq!(vn.base_ev_offset.to_bits(), 0.0_f32.to_bits());
}

#[test]
fn user_dir_loads_valid_and_reports_invalid() {
    let dir = std::env::temp_dir().join(format!("lrprofile-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(
        dir.join("a.lrprofile.json"),
        VN_JSON.replace("\"vn_neutral\"", "\"camera_user1\""),
    )
    .expect("write");
    std::fs::write(dir.join("b.lrprofile.json"), "{not json").expect("write");
    std::fs::write(dir.join("ignored.txt"), "x").expect("write");

    let mut s = ProfileStore::builtin().expect("builtins");
    let failed = s.load_dir(&dir).expect("read_dir");
    assert!(s.get("camera_user1").is_some());
    assert_eq!(failed.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn user_file_cannot_replace_builtin() {
    let mut s = ProfileStore::builtin().expect("builtins");
    assert!(s.insert_json(VN_JSON.as_bytes()).is_err());
}
