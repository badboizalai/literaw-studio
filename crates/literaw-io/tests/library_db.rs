//! `index.db`: schema, WAL concurrency and self-repair (SPEC-U02 T-U02-02).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use literaw_io::library::{IndexError, LibraryIndex, SCHEMA_VERSION};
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

fn lock_exclusively(path: &Path) -> Connection {
    let holder = Connection::open(path).unwrap();
    holder
        .execute_batch("PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE; DELETE FROM kv;")
        .unwrap();
    holder
}

// TC-INT-LIB-003
#[cfg(unix)]
#[test]
fn locked_by_another_connection_is_replaced() {
    let path = dir("locked").join("index.db");
    filled(&path);
    let _holder = lock_exclusively(&path);

    assert_recovered(&LibraryIndex::open(path).unwrap());
}

/// The session runs in memory, the cause is reported and no backup was made.
#[cfg(windows)]
fn assert_kept_in_place(index: &LibraryIndex, dir: &Path) {
    assert!(!index.is_persistent());
    assert_eq!(index.set_aside(), None);
    let error = index.replace_error().expect("cause reported");
    assert!(
        matches!(&*error, IndexError::Io(e) if e.raw_os_error() == Some(32)),
        "{error:?}"
    );
    put(index, "a");
    assert_eq!(count(index), 1);
    let moved = fs::read_dir(dir)
        .unwrap()
        .filter(|e| {
            let name = e.as_ref().unwrap().file_name();
            name.to_string_lossy().contains(".corrupt-")
        })
        .count();
    assert_eq!(moved, 0);
}

/// Opens `path` the way SQLite does: others may read and write but not rename or delete.
#[cfg(windows)]
fn hold(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ_WRITE: u32 = 3;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ_WRITE)
        .open(path)
        .unwrap()
}

// TC-INT-LIB-003: Windows cannot rename a file while its holder lives; nothing is lost.
#[cfg(windows)]
#[test]
fn locked_by_another_connection_keeps_the_old_file() {
    let dir = dir("locked");
    let path = dir.join("index.db");
    filled(&path);
    let holder = lock_exclusively(&path);

    let index = LibraryIndex::open(&path).unwrap();
    assert_kept_in_place(&index, &dir);
    drop(index);
    drop(holder);
    let index = LibraryIndex::open(path).unwrap();
    assert!(index.is_persistent());
    assert_eq!(count(&index), 100);
}

// TC-INT-LIB-003: e.g. an antivirus scan holds the damaged file for a moment.
#[cfg(windows)]
#[test]
fn briefly_held_file_is_replaced() {
    let path = dir("held").join("index.db");
    fs::write(&path, [0x5A; 8192]).unwrap();
    let holder = hold(&path);
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(holder);
    });

    assert_recovered(&LibraryIndex::open(path).unwrap());
    release.join().unwrap();
}

// TC-INT-LIB-003: a database is never separated from its WAL.
#[cfg(windows)]
#[test]
fn held_wal_keeps_the_database_in_place() {
    let dir = dir("held_wal");
    let path = dir.join("index.db");
    let wal = dir.join("index.db-wal");
    fs::write(&path, [0x5A; 8192]).unwrap();
    fs::write(&wal, [0x5A; 64]).unwrap();
    let _holder = hold(&wal);

    assert_kept_in_place(&LibraryIndex::open(&path).unwrap(), &dir);
    assert_eq!(fs::read(&path).unwrap(), [0x5A; 8192]);
    assert!(wal.exists());
}

// TC-INT-LIB-003
#[test]
fn deleted_while_closed_is_recreated() {
    let path = dir("deleted_closed").join("index.db");
    filled(&path);
    fs::remove_file(&path).unwrap();

    let index = LibraryIndex::open(path).unwrap();
    assert!(index.is_persistent());
    assert_eq!(count(&index), 0);
}

// TC-INT-LIB-003: Windows refuses the delete instead, so nothing needs recreating.
#[test]
fn deleted_while_running_is_recreated() {
    let path = dir("deleted").join("index.db");
    let index = LibraryIndex::open(&path).unwrap();
    put(&index, "a");
    assert_eq!(count(&index), 1);
    if cfg!(windows) {
        assert_eq!(fs::remove_file(&path).unwrap_err().raw_os_error(), Some(32));
        assert_eq!(count(&index), 1);
        return;
    }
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

// TC-INT-LIB-003: a folder without write permission.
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
    let error = index.replace_error().expect("cause reported");
    assert!(
        matches!(&*error, IndexError::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied),
        "{error:?}"
    );
    put(&index, "a");
    assert_eq!(count(&index), 1);
}
