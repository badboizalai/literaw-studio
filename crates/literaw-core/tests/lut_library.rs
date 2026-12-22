//! TC-INT-PRF-002 (T-P08-09): cùng nội dung ⇒ cùng id; kill giữa chừng ⇒ không hỏng.

use literaw_core::library::luts::{LutLibrary, lut_id};
use serde_json::json;

fn tmpdir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("literaw-lutlib-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

// TC-INT-PRF-002
#[test]
fn same_content_same_id_single_record() {
    let dir = tmpdir("dedup");
    let lib = LutLibrary::open(&dir).unwrap();
    let bytes = b"LRLUT-fake-payload";
    let (a, new_a) = lib
        .import(bytes, b"src1", |id| json!({"id": id, "name": "a"}))
        .unwrap();
    let (b, new_b) = lib
        .import(bytes, b"src2", |id| json!({"id": id, "name": "b"}))
        .unwrap();
    assert_eq!(a, b);
    assert!(new_a && !new_b);
    assert_eq!(a, lut_id(bytes));
    assert_eq!(a.len(), 18);
    assert!(
        a[2..]
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert_eq!(lib.list().unwrap().len(), 1);
    assert_eq!(lib.read_lutbin(&a).unwrap(), bytes);
    std::fs::remove_dir_all(dir).unwrap();
}

// TC-INT-PRF-002: tiến trình chết sau khi ghi tệp tạm / trước khi ghi index
#[test]
fn killed_mid_write_leaves_no_corruption() {
    let dir = tmpdir("kill");
    let lib = LutLibrary::open(&dir).unwrap();
    let (id, _) = lib.import(b"one", b"s", |id| json!({"id": id})).unwrap();
    // Mô phỏng kill: tệp tạm dở dang.
    std::fs::write(dir.join("u_dead.lutbin.tmp"), b"half").unwrap();
    std::fs::write(dir.join("index.json.tmp"), b"[{").unwrap();
    let lib = LutLibrary::open(&dir).unwrap();
    assert!(!dir.join("u_dead.lutbin.tmp").exists());
    assert!(!dir.join("index.json.tmp").exists());
    assert_eq!(lib.list().unwrap().len(), 1);
    let (id2, new) = lib.import(b"two", b"s", |id| json!({"id": id})).unwrap();
    assert!(new);
    assert_eq!(lib.list().unwrap().len(), 2);
    assert!(lib.remove(&id).unwrap());
    assert!(!lib.remove(&id).unwrap());
    assert!(!lib.lutbin_path(&id).exists());
    assert!(lib.lutbin_path(&id2).exists());
    std::fs::remove_dir_all(dir).unwrap();
}
