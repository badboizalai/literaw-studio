//! Atomic export files and orphan temp cleanup (REQ-P12-03, REQ-P12-04).
#![allow(clippy::expect_used)]

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use literaw_io::export::encode::atomic::{AtomicFile, open_source, sweep_temp};

const CHUNK: [u8; 4096] = [7; 4096];
const CHUNKS: usize = 9;
const CHILD_ENV: &str = "LITERAW_ATOMIC_CHILD";

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("literaw-atomic-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .expect("list")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn export(dir: &Path, name: &str, bytes: &[u8], allow_replace: bool) -> std::io::Result<PathBuf> {
    let mut out = AtomicFile::create(dir, name)?;
    out.write_all(bytes)?;
    out.commit(allow_replace)
}

// TC-INT-EXP-002
#[test]
fn final_name_appears_only_on_commit() {
    let dir = Dir::new("commit");
    let mut out = AtomicFile::create(&dir.0, "ảnh.tif").expect("create");
    out.write_all(b"xxxxdata").expect("write");
    out.seek(SeekFrom::Start(0)).expect("seek");
    out.write_all(b"head").expect("patch");
    assert_eq!(dir.names(), [".ảnh.tif.literaw-tmp"]);
    let path = out.commit(false).expect("commit");
    assert_eq!(path, dir.0.join("ảnh.tif"));
    assert_eq!(dir.names(), ["ảnh.tif"]);
    assert_eq!(fs::read(&path).expect("read"), b"headdata");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_HIDDEN of the temp file must not reach the export.
        assert_eq!(fs::metadata(&path).expect("meta").file_attributes() & 2, 0);
    }
}

// TC-INT-EXP-002
#[test]
fn replaces_only_when_allowed() {
    let dir = Dir::new("replace");
    fs::write(dir.0.join("a.jpg"), b"old").expect("seed");
    let err = export(&dir.0, "a.jpg", b"new", false).expect_err("no replace");
    assert_eq!(err.kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(dir.0.join("a.jpg")).expect("read"), b"old");
    assert_eq!(dir.names(), ["a.jpg"]);
    export(&dir.0, "a.jpg", b"new", true).expect("replace");
    assert_eq!(fs::read(dir.0.join("a.jpg")).expect("read"), b"new");
    assert_eq!(dir.names(), ["a.jpg"]);
}

#[test]
fn drop_removes_temp() {
    let dir = Dir::new("drop");
    let mut out = AtomicFile::create(&dir.0, "a.jpg").expect("create");
    out.write_all(b"half").expect("write");
    drop(out);
    assert!(dir.names().is_empty());
}

#[test]
fn rejects_names_that_are_not_a_file_name() {
    let dir = Dir::new("name");
    for name in ["", "..", "a/b.jpg", "../a.jpg"] {
        let err = AtomicFile::create(&dir.0, name).expect_err(name);
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{name}");
    }
}

#[test]
fn orphan_is_replaced_but_live_temp_is_not() {
    let dir = Dir::new("orphan");
    fs::write(dir.0.join(".a.jpg.literaw-tmp"), b"crashed").expect("seed");
    let live = AtomicFile::create(&dir.0, "a.jpg").expect("orphan replaced");
    let err = AtomicFile::create(&dir.0, "a.jpg").expect_err("live temp");
    assert_eq!(err.kind(), ErrorKind::AlreadyExists);
    drop(live);
}

#[test]
fn sweep_removes_orphans_only() {
    let dir = Dir::new("sweep");
    for name in [".a.jpg.literaw-tmp", "b.literaw-tmp", ".c.tmp", "d.jpg"] {
        fs::write(dir.0.join(name), b"x").expect("seed");
    }
    fs::create_dir(dir.0.join(".dir.literaw-tmp")).expect("subdir");
    let live = AtomicFile::create(&dir.0, "e.jpg").expect("create");
    assert_eq!(sweep_temp(&dir.0), 1);
    assert_eq!(
        dir.names(),
        [
            ".c.tmp",
            ".dir.literaw-tmp",
            ".e.jpg.literaw-tmp",
            "b.literaw-tmp",
            "d.jpg"
        ]
    );
    drop(live);
    assert_eq!(sweep_temp(&dir.0.join("missing")), 0);
}

/// Child half of the kill test: does nothing unless spawned by it.
#[test]
fn child_writer() {
    let Some(dir) = std::env::var_os(CHILD_ENV) else {
        return;
    };
    let mut out = AtomicFile::create(Path::new(&dir), "big.tif").expect("create");
    let mut go = std::io::stdin().lock().lines();
    for _ in 0..CHUNKS {
        out.write_all(&CHUNK).expect("write");
        println!("step");
        go.next();
    }
    out.commit(false).expect("commit");
    println!("step");
    go.next();
}

// TC-INT-EXP-002: kill the writer at 10 points; a final name is never truncated.
#[test]
fn killed_writer_never_leaves_truncated_final_file() {
    for kill_after in 1..=CHUNKS + 1 {
        let dir = Dir::new(&format!("kill-{kill_after}"));
        let mut child = Command::new(std::env::current_exe().expect("exe"))
            .args(["child_writer", "--exact", "--nocapture"])
            .env(CHILD_ENV, &dir.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn");
        let mut stdin = child.stdin.take().expect("stdin");
        let lines = BufReader::new(child.stdout.take().expect("stdout")).lines();
        let mut steps = 0;
        for line in lines {
            if line.expect("line").ends_with("step") {
                steps += 1;
                if steps == kill_after {
                    break;
                }
                writeln!(stdin, "go").expect("go");
            }
        }
        assert_eq!(steps, kill_after);
        child.kill().expect("kill");
        child.wait().expect("wait");

        let done = kill_after > CHUNKS;
        let final_path = dir.0.join("big.tif");
        assert_eq!(final_path.exists(), done, "kill at {kill_after}");
        if done {
            let len = fs::metadata(&final_path).expect("meta").len();
            assert_eq!(len, (CHUNKS * CHUNK.len()) as u64);
        }
        // Next launch: the dead writer's temp is cleaned up.
        assert_eq!(sweep_temp(&dir.0), usize::from(!done));
    }
}

fn stamp(path: &Path) -> (Vec<u8>, SystemTime) {
    let meta = fs::metadata(path).expect("meta");
    (
        fs::read(path).expect("read"),
        meta.modified().expect("mtime"),
    )
}

// TC-INT-IO-003: exporting next to the source leaves it and its sidecar untouched.
#[test]
fn source_and_sidecar_unchanged() {
    let dir = Dir::new("source");
    let raw = dir.0.join("IMG_1.RAF");
    let sidecar = dir.0.join("IMG_1.RAF.literaw.json");
    fs::write(&raw, b"raw bytes").expect("raw");
    fs::write(&sidecar, b"{}").expect("sidecar");
    let before = (stamp(&raw), stamp(&sidecar));

    let mut bytes = Vec::new();
    open_source(&raw)
        .expect("open")
        .read_to_end(&mut bytes)
        .expect("read");
    for name in ["IMG_1.jpg", "IMG_1.tif", "IMG_1.png"] {
        export(&dir.0, name, &bytes, false).expect("export");
    }
    assert_eq!(sweep_temp(&dir.0), 0);

    assert_eq!((stamp(&raw), stamp(&sidecar)), before);
}

// TC-UNIT-IO-003: the source handle cannot write, and only `atomic.rs` opens files for writing.
#[test]
fn source_is_opened_read_only() {
    let dir = Dir::new("readonly");
    let raw = dir.0.join("IMG_1.RAF");
    fs::write(&raw, b"raw").expect("raw");
    assert!(open_source(&raw).expect("open").write_all(b"x").is_err());

    let export_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/export");
    let mut stack = vec![export_src];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).expect("list") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if !path.ends_with("encode/atomic.rs") {
                let code = fs::read_to_string(&path).expect("source");
                // Unit tests below the marker may create fixtures.
                let code = code.split("#[cfg(test)]").next().unwrap_or_default();
                for call in ["OpenOptions", "File::create", "fs::write"] {
                    assert!(!code.contains(call), "{}: {call}", path.display());
                }
            }
        }
    }
}
