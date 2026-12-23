//! `index.db`: schema, WAL concurrency and self-repair (SPEC-U02 T-U02-02).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use literaw_io::library::{LibraryIndex, SCHEMA_VERSION};
use rusqlite::Connection;
use rusqlite::types::Value;

const CONTRACT: &str =
    include_str!("../../../specs/features/SPEC-U02-library-thumbnails/contracts/index.sql");

/// A fresh, empty directory per test.
fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("library_db")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(index: &LibraryIndex, k: &str) {
    let k = k.to_owned();
    index
        .write(move |c| c.execute("INSERT INTO kv VALUES (?1, hex(zeroblob(2000)))", [k]))
        .unwrap();
}

fn count(index: &LibraryIndex) -> i64 {
    index
        .read(|c| c.query_row("SELECT count(*) FROM kv", [], |r| r.get(0)))
        .unwrap()
}

fn filled(path: &Path) {
    let index = LibraryIndex::open(path).unwrap();
    for i in 0..100 {
        put(&index, &i.to_string());
    }
}

/// The new database works and the old file was kept under `.corrupt-<ts>`.
fn assert_recovered(index: &LibraryIndex) {
    assert!(index.is_persistent());
    let aside = index.set_aside().expect("old file renamed");
    let name = aside.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("index.db.corrupt-"), "{name}");
    assert!(aside.exists());
    assert_eq!(count(index), 0);
    put(index, "after");
    assert_eq!(count(index), 1);
}

fn schema(c: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt =
        c.prepare("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    rows.collect()
}

// TC-INT-IO-008
#[test]
fn schema_matches_contract() {
    let path = dir("schema").join("nested/index.db");
    let index = LibraryIndex::open(path).unwrap();
    let contract = Connection::open_in_memory().unwrap();
    contract.execute_batch(CONTRACT).unwrap();

    assert_eq!(
        index.read(schema).unwrap(),
        schema(&contract).unwrap(),
        "schema.sql drifted from contracts/index.sql"
    );
    let pragma = |sql: &'static str| {
        index
            .write(move |c| c.query_row(sql, [], |r| r.get::<_, Value>(0)))
            .unwrap()
    };
    assert_eq!(pragma("PRAGMA journal_mode"), Value::Text("wal".into()));
    assert_eq!(pragma("PRAGMA synchronous"), Value::Integer(1));
    assert_eq!(pragma("PRAGMA foreign_keys"), Value::Integer(1));
    assert_eq!(
        pragma("PRAGMA user_version"),
        Value::Integer(i64::try_from(SCHEMA_VERSION).unwrap())
    );
}

// TC-INT-IO-008
#[test]
fn reopen_keeps_data() {
    let path = dir("reopen").join("index.db");
    filled(&path);
    let index = LibraryIndex::open(path).unwrap();
    assert_eq!(count(&index), 100);
    assert_eq!(index.set_aside(), None);
}

// TC-INT-IO-008
#[test]
fn concurrent_reads_and_writes() {
    let index = LibraryIndex::open(dir("concurrent").join("index.db")).unwrap();
    std::thread::scope(|s| {
        for t in 0..4 {
            let index = &index;
            s.spawn(move || (0..50).for_each(|i| put(index, &format!("{t}-{i}"))));
            s.spawn(move || (0..50).for_each(|_| assert!(count(index) <= 200)));
        }
    });
    assert_eq!(count(&index), 200);
}

// TC-INT-LIB-003
#[test]
fn garbage_in_the_middle_is_recovered() {
    let path = dir("garbage").join("index.db");
    filled(&path);
    let mut file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    let middle = file.metadata().unwrap().len() / 2;
    file.seek(SeekFrom::Start(middle)).unwrap();
    file.write_all(&[0xA5; 4096]).unwrap();
    drop(file);

    assert_recovered(&LibraryIndex::open(path).unwrap());
}

// TC-INT-LIB-003: not a database, truncated, a foreign schema, a newer version.
#[test]
fn unreadable_files_are_recovered() {
    type Damage = fn(&Path);
    let cases: [(&str, Damage); 4] = [
        ("junk", |p| fs::write(p, [0x5A; 8192]).unwrap()),
        ("truncated", |p| {
            filled(p);
            let file = fs::OpenOptions::new().write(true).open(p).unwrap();
            file.set_len(6000).unwrap();
        }),
        ("foreign", |p| {
            let c = Connection::open(p).unwrap();
            c.execute_batch("CREATE TABLE images (x)").unwrap();
        }),
        ("newer", |p| {
            let c = Connection::open(p).unwrap();
            c.execute_batch("PRAGMA user_version = 99").unwrap();
        }),
    ];
    for (name, damage) in cases {
        let path = dir(name).join("index.db");
        damage(&path);
        assert_recovered(&LibraryIndex::open(path).unwrap());
    }
}

// TC-INT-LIB-003
#[test]
fn locked_by_another_connection_is_replaced() {
    let path = dir("locked").join("index.db");
    filled(&path);
    let holder = Connection::open(&path).unwrap();
    holder
        .execute_batch("PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE; DELETE FROM kv;")
        .unwrap();

    assert_recovered(&LibraryIndex::open(path).unwrap());
}

// TC-INT-LIB-003
#[test]
fn deleted_while_running_is_recreated() {
    let path = dir("deleted").join("index.db");
    let index = LibraryIndex::open(&path).unwrap();
    put(&index, "a");
    assert_eq!(count(&index), 1);
    fs::remove_file(&path).unwrap();

    assert_eq!(count(&index), 0);
    assert_eq!(index.generation(), 1);
    put(&index, "b");
    drop(index);
    assert_eq!(count(&LibraryIndex::open(path).unwrap()), 1);
}

// TC-INT-LIB-003
#[test]
fn corrupted_while_running_is_recovered() {
    let path = dir("live").join("index.db");
    filled(&path);
    let index = LibraryIndex::open(&path).unwrap();
    // The last close checkpointed the WAL, so reads hit the damaged file.
    fs::write(&path, vec![0x5A; 64 * 1024]).unwrap();

    let first = index.read(|c| c.query_row("SELECT count(*) FROM kv", [], |r| r.get::<_, i64>(0)));
    assert!(first.is_err());
    assert_eq!(index.generation(), 1);
    assert_recovered(&index);
}

// TC-INT-LIB-003: e.g. Windows refuses to rename a file another process holds.
#[cfg(unix)]
#[test]
fn falls_back_to_memory_when_rename_fails() {
    use std::os::unix::fs::PermissionsExt;

    let dir = dir("readonly");
    let path = dir.join("index.db");
    fs::write(&path, [0x5A; 8192]).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let index = LibraryIndex::open(path);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();

    let index = index.unwrap();
    assert!(!index.is_persistent());
    put(&index, "a");
    assert_eq!(count(&index), 1);
}
