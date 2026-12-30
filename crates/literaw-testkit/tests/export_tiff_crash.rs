//! SPEC-P12 T-P12-15 — crash safety of a real 61 MP TIFF export.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use literaw_color::icc::{TargetKind, icc_bytes_for};

use literaw_io::export::encode::atomic::sweep_temp;
use literaw_io::export::encode::tiff::TiffEncoder;
use literaw_io::export::encode::{Encoder, RowInfo, RowSink};
use literaw_io::export::metadata::{MetadataWriter, SourceMeta, read_exif};
use literaw_io::export::parse;
use serde_json::json;

const W: u32 = 9536;
const H: u32 = 6400;
const BAND_ROWS: u32 = 128;
const COMMITTED: usize = (H / BAND_ROWS) as usize + 1;
const FILE: &str = "export.tif";
const WRITER_DIR: &str = "LITERAW_TEST_EXPORT_TIFF_CRASH_DIR";

// TC-E2E-007 — encoder and atomic-file portion.
#[test]
fn killed_tiff_writer_never_exposes_partial_output() {
    let reference = tempfile::tempdir().unwrap();
    write_tiff(reference.path(), || {});
    let complete = fs::read(reference.path().join(FILE)).unwrap();
    assert!(!read_exif(&complete).unwrap().is_empty());
    for stop in [1, 3, 7, 12, 18, 24, 31, 43, COMMITTED - 1, COMMITTED] {
        let dir = tempfile::tempdir().unwrap();
        kill_writer(dir.path(), stop);
        let committed = stop == COMMITTED;
        let final_path = dir.path().join(FILE);
        assert_eq!(final_path.exists(), committed, "checkpoint {stop}");
        if committed {
            assert!(
                fs::read(final_path).unwrap() == complete,
                "checkpoint {stop}"
            );
        }
        assert_eq!(sweep_temp(dir.path()), usize::from(!committed));
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            usize::from(committed)
        );
    }
    eprintln!("TC-E2E-007: real 61 MP TIFF, 10 process kills, all orphans removed");
}

fn write_tiff(dir: &Path, mut checkpoint: impl FnMut()) {
    let settings = parse(
        &json!({
            "format": {"kind": "tiff", "bits": "16", "compression": "deflate"},
            "colorSpace": "srgb",
            "destination": {"kind": "sameAsSource"}
        }),
        false,
    )
    .unwrap();
    let metadata = MetadataWriter::build(
        &SourceMeta::default(),
        W,
        H,
        settings.resize.dpi,
        settings.color_space,
        settings.metadata.policy,
        env!("CARGO_PKG_VERSION"),
    );
    let icc = icc_bytes_for(TargetKind::Srgb).unwrap();
    let mut encoder = TiffEncoder::new_temp(dir, FILE, &settings, &icc, &metadata).unwrap();
    encoder
        .begin(RowInfo {
            width: W,
            height: H,
            channels: 3,
            bits: 16,
        })
        .unwrap();
    let mut band = vec![0_u8; (W * BAND_ROWS * 6) as usize];
    for y in (0..H).step_by(BAND_ROWS as usize) {
        // Vary the bands so a truncated or reordered image differs from the reference file.
        band.fill(u8::try_from(y / BAND_ROWS).unwrap());
        encoder.push_band(y, BAND_ROWS, &band).unwrap();
        checkpoint();
    }
    encoder.finish().unwrap();
    encoder.commit(false).unwrap();
    checkpoint();
}

#[test]
fn tiff_crash_child() {
    let Some(dir) = std::env::var_os(WRITER_DIR) else {
        return;
    };
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    write_tiff(Path::new(&dir), || {
        writeln!(stdout, "\ncheckpoint").unwrap();
        stdout.flush().unwrap();
        let mut line = String::new();
        stdin.read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "go");
    });
}

fn kill_writer(dir: &Path, stop: usize) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tiff_crash_child", "--nocapture"])
        .env(WRITER_DIR, dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let mut seen = 0;
    for line in stdout.lines() {
        match line.as_deref() {
            Ok("checkpoint") => {
                seen += 1;
                if seen == stop || writeln!(stdin, "go").is_err() {
                    break;
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let killed = child.kill();
    let status = child.wait().unwrap();
    assert_eq!(seen, stop, "child exited before checkpoint {stop}");
    killed.unwrap();
    assert!(!status.success());
}
