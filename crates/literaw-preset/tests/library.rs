#![allow(clippy::expect_used)]

use literaw_preset::{
    LibraryDirs, LibraryError, PresetLibrary, PresetListFilter, PresetNameText, PresetSource,
    PresetSourceFilter, fold_search_text,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tempfile::TempDir;

fn write_preset_json(dir: &Path, rel: &str, id: &str, name_json: &str, tags: &[&str]) -> PathBuf {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create preset parent");
    }
    let tags_json = serde_json::to_string(tags).expect("serialize tags");
    let body = format!(
        r#"{{
  "schema_version": 1,
  "id": "{id}",
  "version": "1.0.0",
  "name": {name_json},
  "category": "portrait",
  "tags": {tags_json},
  "amount_default": 80,
  "groups": ["tone"],
  "params_schema_version": 2,
  "params": {{ "tone": {{ "shadows": 15 }} }}
}}"#
    );
    fs::write(&path, body).expect("write preset");
    path
}

fn setup_dirs() -> (TempDir, LibraryDirs) {
    let tmp = TempDir::new().expect("tempdir");
    let dirs = LibraryDirs {
        system_dir: tmp.path().join("system"),
        user_dir: tmp.path().join("user"),
        packs_dir: tmp.path().join("packs"),
    };
    fs::create_dir_all(&dirs.system_dir).expect("mkdir system");
    fs::create_dir_all(&dirs.user_dir).expect("mkdir user");
    fs::create_dir_all(&dirs.packs_dir).expect("mkdir packs");
    (tmp, dirs)
}

// TC-INT-PRESET-004 (AC-L01-10, REQ-L01-17, REQ-L01-23):
// Sources (system/user/pack), accent-insensitive Vietnamese search, rename, favorite, move,
// reorder persistence across restart, read-only protection for system/pack, and delete via Trash.
#[test]
#[allow(clippy::too_many_lines)]
fn tc_int_preset_004_library_sources_search_persist_and_trash() {
    let (tmp, dirs) = setup_dirs();

    // System preset (key name, read-only).
    write_preset_json(
        &dirs.system_dir,
        "vn_kem_01.literaw-preset.json",
        "vn_kem_01",
        r#"{ "key": "preset.builtin.vn_kem_01" }"#,
        &["film", "warm"],
    );
    // User preset with Vietnamese diacritics.
    let user_path = write_preset_json(
        &dirs.user_dir,
        "u_0000000000000001.literaw-preset.json",
        "u_0000000000000001",
        r#"{ "vi": "Tone kém dịu", "en": "Soft Cream" }"#,
        &["film", "cream"],
    );
    // Pack preset (read-only).
    write_preset_json(
        &dirs.packs_dir,
        "vn_trend_2026/cn_cold_01.literaw-preset.json",
        "cn_cold_01",
        r#"{ "vi": "Cưới mộc Đà Lạt", "en": "Dalat Rustic Wedding" }"#,
        &["wedding", "rustic"],
    );
    // Invalid preset file in user_dir must not crash scan and must be skipped (REQ-L01-15).
    fs::write(dirs.user_dir.join("broken.literaw-preset.json"), b"{bad").expect("write broken");

    let lib = PresetLibrary::open_background(dirs.clone());
    let all = lib.list(&PresetListFilter::default());
    assert_eq!(all.len(), 3);

    // Sources & readonly flags.
    let sys = all.iter().find(|p| p.id == "vn_kem_01").expect("system");
    assert_eq!(sys.source, PresetSource::System);
    assert!(sys.readonly);
    assert_eq!(sys.name_key.as_deref(), Some("preset.builtin.vn_kem_01"));

    let usr = all
        .iter()
        .find(|p| p.id == "u_0000000000000001")
        .expect("user");
    assert_eq!(usr.source, PresetSource::User);
    assert!(!usr.readonly);

    let pack = all.iter().find(|p| p.id == "cn_cold_01").expect("pack");
    assert_eq!(pack.source, PresetSource::Pack);
    assert_eq!(pack.pack_id.as_deref(), Some("vn_trend_2026"));
    assert!(pack.readonly);

    // Accent-insensitive Vietnamese search (AC-L01-10: "tone kem", "tone kém", "kem", "da lat", tag "film").
    assert_eq!(fold_search_text("Đà Lạt — Tone kém"), "da lat — tone kem");
    for query in ["tone kem", "tone kém", "kem", "soft cream"] {
        let hits = lib.list(&PresetListFilter {
            text: Some(query.to_owned()),
            ..Default::default()
        });
        assert!(
            hits.iter().any(|p| p.id == "u_0000000000000001"),
            "query {query:?} should match user preset"
        );
    }
    let dalat = lib.list(&PresetListFilter {
        text: Some("cuoi moc da lat".to_owned()),
        ..Default::default()
    });
    assert_eq!(dalat.len(), 1);
    assert_eq!(dalat[0].id, "cn_cold_01");

    let film_hits = lib.list(&PresetListFilter {
        tag: Some("film".to_owned()),
        ..Default::default()
    });
    assert_eq!(film_hits.len(), 2);

    // Source filter.
    let pack_only = lib.list(&PresetListFilter {
        source: Some(PresetSourceFilter::Pack),
        ..Default::default()
    });
    assert_eq!(pack_only.len(), 1);
    assert_eq!(pack_only[0].id, "cn_cold_01");

    // Favorite (works on system & pack too), rename, move, reorder.
    lib.set_favorite("vn_kem_01", true).expect("fav system");
    lib.set_favorite("cn_cold_01", true).expect("fav pack");
    lib.rename(
        "u_0000000000000001",
        PresetNameText {
            vi: "Tone kem mới".to_owned(),
            en: Some("New Cream".to_owned()),
        },
    )
    .expect("rename user");
    lib.move_to_folder("u_0000000000000001", Some("wedding"))
        .expect("move user");
    assert!(!user_path.exists());
    assert!(
        dirs.user_dir
            .join("wedding/u_0000000000000001.literaw-preset.json")
            .exists()
    );
    lib.reorder(&[
        "cn_cold_01".to_owned(),
        "u_0000000000000001".to_owned(),
        "vn_kem_01".to_owned(),
    ])
    .expect("reorder");

    // System and pack presets cannot be renamed, moved, or deleted (REQ-L01-17).
    assert!(matches!(
        lib.rename(
            "vn_kem_01",
            PresetNameText {
                vi: "x".to_owned(),
                en: None
            }
        ),
        Err(LibraryError::ReadOnly)
    ));
    assert!(matches!(
        lib.move_to_folder("cn_cold_01", Some("x")),
        Err(LibraryError::ReadOnly)
    ));
    assert!(matches!(
        lib.delete("vn_kem_01"),
        Err(LibraryError::ReadOnly)
    ));
    assert!(matches!(
        lib.delete("cn_cold_01"),
        Err(LibraryError::ReadOnly)
    ));

    // Persistence across restart (re-open library from same dirs).
    let reopened = PresetLibrary::open(dirs.clone());
    let ordered = reopened.list(&PresetListFilter::default());
    let ids: Vec<&str> = ordered.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["cn_cold_01", "u_0000000000000001", "vn_kem_01"]);
    assert!(ordered[0].favorite);
    assert!(!ordered[1].favorite);
    assert_eq!(ordered[1].folder.as_deref(), Some("wedding"));
    assert_eq!(
        ordered[1].name_text.as_ref().map(|n| n.vi.as_str()),
        Some("Tone kem mới")
    );
    assert!(ordered[2].favorite);

    // Favorites-only filter.
    let favs = reopened.list(&PresetListFilter {
        favorites_only: Some(true),
        ..Default::default()
    });
    assert_eq!(favs.len(), 2);

    // Import valid file and reject invalid file (REQ-L01-14, REQ-L01-15).
    let import_src = tmp.path().join("external.literaw-preset.json");
    write_preset_json(
        tmp.path(),
        "external.literaw-preset.json",
        "ext_01",
        r#"{ "vi": "Nhập ngoài" }"#,
        &["travel"],
    );
    let (imported_id, _report) = reopened.import_file(&import_src).expect("import valid");
    assert_eq!(imported_id, "ext_01");
    assert!(reopened.get("ext_01").is_ok());

    let bad_src = tmp.path().join("bad.literaw-preset.json");
    fs::write(&bad_src, b"{not json").expect("write bad");
    assert!(matches!(
        reopened.import_file(&bad_src),
        Err(LibraryError::InvalidPreset(_))
    ));

    // Delete user preset via OS Trash (DEC-053).
    reopened
        .delete("u_0000000000000001")
        .expect("delete user preset via trash");
    assert!(
        !dirs
            .user_dir
            .join("wedding/u_0000000000000001.literaw-preset.json")
            .exists()
    );
    assert!(matches!(
        reopened.get("u_0000000000000001"),
        Err(LibraryError::NotFound)
    ));
}

// TC-PERF-PRESET-001 (AC-L01-10, REQ-L01-17):
// 2 000 presets across system + user + 3 packs; accent-insensitive search <= 100 ms p95.
#[test]
fn tc_perf_preset_001_search_2000_presets_under_100ms() {
    let (_tmp, dirs) = setup_dirs();

    for i in 0..2000_u32 {
        let id = format!("p_{i:04}");
        let (dir, rel, name) = match i % 5 {
            0 => (
                &dirs.system_dir,
                format!("{id}.literaw-preset.json"),
                format!(r#"{{ "key": "preset.builtin.{id}" }}"#),
            ),
            1 => (
                &dirs.user_dir,
                format!("{id}.literaw-preset.json"),
                if i == 1001 {
                    r#"{ "vi": "Tone kém cổ điển", "en": "Classic Cream" }"#.to_owned()
                } else {
                    format!(r#"{{ "vi": "Chân dung ánh nắng {i}", "en": "Sunny Portrait {i}" }}"#)
                },
            ),
            m => (
                &dirs.packs_dir,
                format!("pack_{m}/{id}.literaw-preset.json"),
                format!(r#"{{ "vi": "Phim nhựa Đà Lạt {i}", "en": "Film Look {i}" }}"#),
            ),
        };
        let tags: &[&str] = if i % 10 == 0 {
            &["film", "warm"]
        } else {
            &["portrait"]
        };
        write_preset_json(dir, &rel, &id, &name, tags);
    }

    let lib = PresetLibrary::open(dirs);
    assert_eq!(lib.list(&PresetListFilter::default()).len(), 2000);

    let queries = ["tone kem", "tone kém", "kem", "da lat", "sunny portrait"];
    let mut times_ms = Vec::with_capacity(20);
    for round in 0..20 {
        let q = queries[round % queries.len()];
        let t0 = Instant::now();
        let hits = lib.list(&PresetListFilter {
            text: Some(q.to_owned()),
            ..Default::default()
        });
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(!hits.is_empty(), "query {q:?} must return hits");
        times_ms.push(elapsed_ms);
    }
    times_ms.sort_by(f64::total_cmp);
    let p95 = times_ms[(times_ms.len() * 95) / 100];
    assert!(
        p95 <= 100.0,
        "search 2 000 presets p95 = {p95:.2} ms > 100 ms budget"
    );
}
