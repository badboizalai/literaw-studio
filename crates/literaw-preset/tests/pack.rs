//! SPEC-L01 AC-L01-13: `.literaw-pack` install, uninstall, export and hostile packs.
#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signer, SigningKey};
use literaw_core::library::luts::LutLibrary;
use literaw_preset::{
    LibraryDirs, LibraryError, PACK_MAX_ENTRIES, PackImport, PackTrust, PresetLibrary,
    PresetListFilter, PresetSource, PresetSummary, check_pack,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const CUBE: &[u8] = b"LUT_1D_SIZE 2\n0 0 0\n1 1 1\n";

struct Env {
    root: tempfile::TempDir,
    keys: &'static [[u8; 32]],
}

impl Env {
    fn new() -> Self {
        let keys = Box::leak(Box::new([publisher().verifying_key().to_bytes()]));
        Self {
            root: tempfile::tempdir().unwrap(),
            keys,
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    fn open(&self) -> PresetLibrary {
        let dirs = LibraryDirs {
            system_dir: self.dir("system"),
            user_dir: self.dir("user"),
            packs_dir: self.dir("packs"),
        };
        PresetLibrary::open_with_keys(dirs, self.keys)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn add_user_preset(&self, id: &str) -> PathBuf {
        fs::create_dir_all(self.dir("user")).unwrap();
        self.write(
            &format!("user/{id}.literaw-preset.json"),
            &preset(id, json!({})),
        )
    }
}

fn publisher() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

fn preset(id: &str, extra: Value) -> Vec<u8> {
    let mut json = json!({
        "schema_version": 1, "id": id, "version": "1.0.0", "name": {"vi": id},
        "amount_default": 80, "groups": ["tone"], "params_schema_version": 2,
        "params": {"tone": {"shadows": 10}}
    });
    if let Value::Object(extra) = extra {
        json.as_object_mut().unwrap().extend(extra);
    }
    serde_json::to_vec(&json).unwrap()
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut out, byte| {
            write!(out, "{byte:02x}").unwrap();
            out
        })
}

fn deflated() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(*name, deflated()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn manifest(id: &str, files: &[(&str, &[u8])]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|(path, bytes)| json!({"path": path, "sha256": sha256(bytes), "bytes": bytes.len()}))
        .collect();
    json!({
        "pack_schema_version": 1, "id": id, "version": "1.0.0", "name": {"vi": "Gói"},
        "files": files
    })
}

fn pack_with(manifest: &Value, files: &[(&str, &[u8])], key: Option<&SigningKey>) -> Vec<u8> {
    let manifest = serde_json::to_vec(manifest).unwrap();
    let signature = key.map(|key| key.sign(&manifest).to_bytes());
    let mut entries: Vec<(&str, &[u8])> = vec![("pack.json", &manifest)];
    if let Some(signature) = &signature {
        entries.push(("pack.sig", signature));
    }
    entries.extend(files);
    zip_of(&entries)
}

fn pack(id: &str, files: &[(&str, &[u8])], key: Option<&SigningKey>) -> Vec<u8> {
    pack_with(&manifest(id, files), files, key)
}

fn pack_presets(library: &PresetLibrary) -> Vec<PresetSummary> {
    let mut all = library.list(&PresetListFilter::default());
    all.retain(|p| p.source == PresetSource::Pack);
    all
}

fn is_empty(dir: &Path) -> bool {
    fs::read_dir(dir).map_or(true, |mut entries| entries.next().is_none())
}

// TC-INT-PRESET-007
#[test]
fn trust_decides_confirmation_and_uninstall_keeps_user_presets() {
    let env = Env::new();
    let user_file = env.add_user_preset("mine");
    let user_bytes = fs::read(&user_file).unwrap();
    let library = env.open();
    let luts = env.dir("luts");
    let one = preset("one", json!({}));
    let two = preset("two", json!({}));
    let files: [(&str, &[u8]); 3] = [
        ("presets/one.literaw-preset.json", &one),
        ("presets/two.literaw-preset.json", &two),
        ("LICENSE.txt", b"CC0"),
    ];

    let signed = env.write("a", &pack("signed", &files, Some(&publisher())));
    assert_eq!(
        library.import_pack(&signed, false, &luts).unwrap(),
        PackImport::Installed {
            pack_id: "signed".into(),
            imported: 2,
            trust: PackTrust::Verified
        }
    );
    // The label survives a restart.
    for library in [&library, &env.open()] {
        let installed = pack_presets(library);
        assert_eq!(installed.len(), 2);
        assert!(installed.iter().all(|p| p.verified && p.readonly));
    }
    assert_eq!(library.uninstall_pack("signed").unwrap(), 2);
    assert!(is_empty(&env.dir("packs")));

    // Unsigned, signed by someone else, and a signature that is not one.
    let stranger = SigningKey::from_bytes(&[9; 32]);
    let json = serde_json::to_vec(&manifest("other", &files)).unwrap();
    let mut entries: Vec<(&str, &[u8])> = vec![("pack.json", &json), ("pack.sig", b"no")];
    entries.extend(files);
    for bytes in [
        pack("other", &files, None),
        pack("other", &files, Some(&stranger)),
        zip_of(&entries),
    ] {
        let path = env.write("b", &bytes);
        assert_eq!(
            library.import_pack(&path, false, &luts).unwrap(),
            PackImport::NeedsConfirmation {
                pack_id: "other".into()
            }
        );
        assert!(is_empty(&env.dir("packs")));
        assert_eq!(
            library.import_pack(&path, true, &luts).unwrap(),
            PackImport::Installed {
                pack_id: "other".into(),
                imported: 2,
                trust: PackTrust::Unverified
            }
        );
        assert!(pack_presets(&library).iter().all(|p| !p.verified));
        assert_eq!(library.uninstall_pack("other").unwrap(), 2);
    }

    for id in ["other", "", "..", "../user", "."] {
        assert!(matches!(
            library.uninstall_pack(id),
            Err(LibraryError::NotFound)
        ));
    }
    assert_eq!(fs::read(&user_file).unwrap(), user_bytes);
    assert_eq!(library.list(&PresetListFilter::default()).len(), 1);
    assert!(!luts.exists());
}

// TC-INT-PRESET-007
#[test]
fn replaces_the_same_pack_and_never_hides_another_preset() {
    let env = Env::new();
    env.add_user_preset("mine");
    let library = env.open();
    let luts = env.dir("luts");
    let path = "presets/a.literaw-preset.json";
    let clashing = preset("mine", json!({"from_newer_app": {"kept": true}}));
    let v1 = env.write("v1", &pack("p", &[(path, &clashing)], None));
    library.import_pack(&v1, true, &luts).unwrap();

    let renamed = pack_presets(&library).remove(0).id;
    assert!(renamed.starts_with("u_"));
    assert_eq!(
        library.get(&renamed).unwrap().file.extra["from_newer_app"]["kept"],
        true
    );
    let reopened = env.open();
    assert_eq!(reopened.list(&PresetListFilter::default()).len(), 2);
    let mine = reopened.list(&PresetListFilter {
        text: Some("mine".into()),
        ..PresetListFilter::default()
    });
    assert!(mine.iter().any(|p| p.source == PresetSource::User));

    // Same content again keeps the id, so favourites and History still match.
    library.import_pack(&v1, true, &luts).unwrap();
    assert_eq!(pack_presets(&library)[0].id, renamed);

    let next = preset("next", json!({}));
    let v2 = env.write("v2", &pack("p", &[(path, &next)], None));
    library.import_pack(&v2, true, &luts).unwrap();
    let ids: Vec<String> = pack_presets(&library).into_iter().map(|p| p.id).collect();
    assert_eq!(ids, ["next"]);
    assert_eq!(fs::read_dir(env.dir("packs")).unwrap().count(), 1);
}

// TC-INT-PRESET-007
#[test]
fn opening_the_library_recovers_from_a_killed_install() {
    let env = Env::new();
    for (dir, id) in [
        (".tmp-1-0", "partial"),
        (".old-kept", "kept"),
        (".old-done", "stale"),
        ("done", "done"),
    ] {
        let dir = env.dir("packs").join(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.literaw-preset.json"), preset(id, json!({}))).unwrap();
    }
    let ids: Vec<String> = pack_presets(&env.open())
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, ["done", "kept"]);
    let mut dirs: Vec<_> = fs::read_dir(env.dir("packs"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    dirs.sort();
    assert_eq!(dirs, ["done", "kept"]);
}

fn lut_preset(id: &str, file: &str, cube: &[u8]) -> Vec<u8> {
    preset(
        id,
        json!({
            "groups": ["look"],
            "params": {"look": {"lut_id": "pack_lut", "amount": 70}},
            "assets": {"lut": {"file": file, "sha256": sha256(cube), "license": "CC0-1.0"}}
        }),
    )
}

// TC-INT-PRESET-007
#[test]
fn a_failed_lut_rolls_the_whole_install_back() {
    let env = Env::new();
    let library = env.open();
    let luts = env.dir("luts");
    let broken = b"LUT_3D_SIZE 33\n";
    let good_preset = lut_preset("good", "luts/good.cube", CUBE);
    let bad_preset = lut_preset("bad", "luts/bad.cube", broken);
    let files: [(&str, &[u8]); 4] = [
        ("a.literaw-preset.json", &good_preset),
        ("b.literaw-preset.json", &bad_preset),
        ("luts/good.cube", CUBE),
        ("luts/bad.cube", broken),
    ];
    let path = env.write("p", &pack("p", &files, None));
    let err = library.import_pack(&path, true, &luts).unwrap_err();
    assert!(
        matches!(&err, LibraryError::InvalidPreset(e) if e.reason == "invalid_lut_asset"),
        "{err}"
    );
    assert!(is_empty(&env.dir("packs")));
    assert!(LutLibrary::open(&luts).unwrap().list().unwrap().is_empty());
    assert!(pack_presets(&library).is_empty());
}

// TC-INT-PRESET-007
#[test]
fn exports_user_luts_only_with_consent_and_reinstalls_them() {
    let source = Env::new();
    let library = source.open();
    let source_luts = source.dir("luts");
    let with_lut = lut_preset("film", "film.cube", CUBE);
    let files: [(&str, &[u8]); 2] = [("film.literaw-preset.json", &with_lut), ("film.cube", CUBE)];
    let path = source.write("p", &pack("p", &files, None));
    library.import_pack(&path, true, &source_luts).unwrap();
    let lut_id = library.get("film").unwrap().file.params["look"]["lut_id"].clone();
    assert!(lut_id.as_str().unwrap().starts_with("u_"));

    let luts = LutLibrary::open(&source_luts).unwrap();
    let ids = ["film".to_owned()];
    let dir = source.root.path();
    for (name, consent) in [
        ("plain.literaw-pack", None),
        ("full.literaw-pack", Some(&luts)),
    ] {
        // No `skin_protect` in a look preset: reported (REQ-L01-10).
        assert_eq!(
            library.export_pack(&ids, consent, dir, name).unwrap(),
            ["film"]
        );
        let zip = ZipArchive::new(File::open(dir.join(name)).unwrap()).unwrap();
        assert_eq!(
            zip.file_names().any(|n| n.unwrap().ends_with(".cube")),
            consent.is_some()
        );
        let bytes = fs::read(dir.join(name)).unwrap();
        library.export_pack(&ids, consent, dir, name).unwrap_err();
        assert_eq!(fs::read(dir.join(name)).unwrap(), bytes);
    }
    for ids in [vec![], vec!["film".to_owned(), "film".to_owned()]] {
        assert!(matches!(
            library.export_pack(&ids, None, dir, "x.literaw-pack"),
            Err(LibraryError::InvalidArg { path: "presetIds" })
        ));
    }
    assert!(!dir.join("x.literaw-pack").exists());

    let target = Env::new();
    let other = target.open();
    let target_luts = target.dir("luts");
    other
        .import_pack(&dir.join("full.literaw-pack"), true, &target_luts)
        .unwrap();
    let installed = other.get("film").unwrap().file;
    assert_eq!(installed.params["look"]["amount"], 70);
    let installed_id = installed.params["look"]["lut_id"].as_str().unwrap();
    let records = LutLibrary::open(&target_luts).unwrap().list().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["id"], installed_id);
}

fn symlink_pack() -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("pack.json", deflated()).unwrap();
    let files: [(&str, &[u8]); 1] = [("link", b"/etc/passwd")];
    zip.write_all(&serde_json::to_vec(&manifest("p", &files)).unwrap())
        .unwrap();
    zip.add_symlink("link", "/etc/passwd", deflated()).unwrap();
    zip.finish().unwrap().into_inner()
}

// TC-UNIT-PRESET-027
#[test]
#[allow(clippy::too_many_lines)] // one table
fn hostile_packs_are_refused_and_leave_nothing_behind() {
    const P: &str = "a.literaw-preset.json";
    let good = preset("a", json!({}));
    let ok: (&str, &[u8]) = (P, &good);
    let edited = |pointer: &str, value: Value| {
        let mut json = manifest("p", &[ok]);
        *json.pointer_mut(pointer).unwrap() = value;
        pack_with(&json, &[ok], None)
    };
    let with_file = |name: &str| pack("p", &[ok, (name, b"x")], None);
    let zeros = vec![0_u8; 8 << 20];
    let many: Vec<String> = (0..3000).map(|i| format!("f{i}")).collect();
    let many: Vec<(&str, &[u8])> = many.iter().map(|n| (n.as_str(), &b""[..])).collect();
    assert!(many.len() > PACK_MAX_ENTRIES);
    let too_strong = preset("a", json!({"amount_default": 120}));
    let no_lut = lut_preset("a", "gone.cube", CUBE);

    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("not a zip", b"hello".to_vec(), "invalid_zip"),
        (
            "zip bomb",
            pack("p", &[ok, ("z", &zeros)], None),
            "ratio_too_high",
        ),
        (
            "bomb with a false size",
            edited("/files/0/bytes", json!(5)),
            "size_mismatch",
        ),
        (
            "300 MiB declared",
            edited("/files/0/bytes", json!(300 << 20)),
            "pack_too_large",
        ),
        (
            "size overflow",
            edited("/files/0/bytes", json!(u64::MAX)),
            "pack_too_large",
        ),
        ("parent path", with_file("../evil"), "unsafe_path"),
        (
            "nested parent path",
            with_file("a/../../evil"),
            "unsafe_path",
        ),
        ("absolute path", with_file("/etc/evil"), "unsafe_path"),
        ("drive path", with_file("C:/evil"), "unsafe_path"),
        ("backslash path", with_file("..\\evil"), "unsafe_path"),
        ("device name", with_file("luts/NUL.cube"), "unsafe_path"),
        (
            "same name on Windows",
            with_file("A.literaw-preset.JSON"),
            "duplicate_path",
        ),
        (
            "file used as folder",
            with_file("a.literaw-preset.json/x"),
            "duplicate_path",
        ),
        ("symlink", symlink_pack(), "unsupported_entry"),
        (
            "wrong sha256",
            edited("/files/0/sha256", json!("0".repeat(64))),
            "hash_mismatch",
        ),
        ("3000 entries", zip_of(&many), "too_many_entries"),
        ("no manifest", zip_of(&[ok]), "missing_manifest"),
        (
            "unlisted file",
            pack_with(&manifest("p", &[ok]), &[ok, ("x", b"x")], None),
            "unlisted_file",
        ),
        (
            "listed but absent",
            pack_with(&manifest("p", &[ok, ("x", b"x")]), &[ok], None),
            "missing_file",
        ),
        ("id as path", edited("/id", json!("../user")), "invalid_id"),
        (
            "newer format",
            edited("/pack_schema_version", json!(2)),
            "unsupported_version",
        ),
        (
            "amount_default 120",
            pack("p", &[(P, &too_strong)], None),
            "out_of_range",
        ),
        (
            "missing LUT",
            pack("p", &[(P, &no_lut)], None),
            "missing_file",
        ),
        (
            "same id twice",
            pack("p", &[ok, ("b.literaw-preset.json", &good)], None),
            "duplicate_id",
        ),
        ("no presets", pack("p", &[("x", b"x")], None), "no_presets"),
    ];
    assert!(cases.len() >= 20);

    let env = Env::new();
    let user_file = env.add_user_preset("mine");
    let user_bytes = fs::read(&user_file).unwrap();
    let library = env.open();
    for (name, bytes, reason) in cases {
        let path = env.write("evil.literaw-pack", &bytes);
        // Refused before the user is even asked, and again when they insist.
        for accept in [false, true] {
            match library.import_pack(&path, accept, &env.dir("luts")) {
                Err(LibraryError::InvalidPreset(err)) => assert_eq!(err.reason, reason, "{name}"),
                other => panic!("{name}: {other:?}"),
            }
        }
        check_pack(Cursor::new(&bytes), &[]).unwrap_err();
        assert!(is_empty(&env.dir("packs")), "{name}");
    }
    let mut left: Vec<_> = fs::read_dir(env.root.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["evil.literaw-pack", "packs", "user"]);
    assert_eq!(fs::read(user_file).unwrap(), user_bytes);
}
