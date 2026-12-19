//! T-P12-04 — `NameGenerator`: template, sanitising, length and conflicts.
//! `contracts/filename-template.md`.

#![allow(clippy::expect_used, clippy::panic, clippy::too_many_lines)]

use literaw_io::export::{NameContext, NameGenerator, Overwrite, Resolution};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// 2026-12-16T10:30:45Z
const T: i64 = 1_797_417_045_000;

fn ctx() -> NameContext {
    NameContext {
        original_stem: "DSC0001".into(),
        capture_time_ms: Some(T),
        mtime_ms: 0,
        seq: 7,
        camera: Some("X-T5".into()),
        preset: Some("Web".into()),
        rating: 4,
    }
}

fn utc() -> NameGenerator {
    NameGenerator::new(|_| 0)
}

fn render(template: &str, c: &NameContext) -> String {
    utc()
        .render(template, c, Path::new("/out"), "jpg")
        .unwrap_or_else(|v| panic!("{template}: {v:?}"))
}

fn stem(original: &str) -> NameContext {
    NameContext {
        original_stem: original.into(),
        ..ctx()
    }
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `dir/name-9999.jpg`, the length bounded by REQ-P12-15.
fn worst_len(dir: &str, name: &str) -> usize {
    units(dir) + 1 + units(name) + "-9999.jpg".len()
}

// TC-UNIT-IO-002
#[test]
fn io_002_name_seq_forbidden_chars_and_long_names() {
    assert_eq!(render("{name}_{seq}", &ctx()), "DSC0001_007");
    assert_eq!(render("{name}_{seq:3}", &ctx()), "DSC0001_007");
    assert_eq!(
        render(r#"a\b/c:d*e?f"g<h>i|j"#, &ctx()),
        "a_b_c_d_e_f_g_h_i_j"
    );
    assert_eq!(render("{original}", &stem("a/b:c\u{1}d\u{1f}")), "a_b_c_d_");

    let dir = "/out";
    let name = render("{original}_{seq}", &stem(&"x".repeat(300)));
    assert_eq!(worst_len(dir, &name), 240);
    assert!(name.ends_with("x_007"), "only the original part is cut");
}

// TC-UNIT-EXP-004
#[test]
fn exp_004_template_table() {
    let by_template: &[(&str, &str)] = &[
        ("{original}", "DSC0001"),
        ("{name}", "DSC0001"),
        ("{original}{original}", "DSC0001DSC0001"),
        ("{original}_{seq:000}", "DSC0001_007"),
        ("{name}_{seq:3}", "DSC0001_007"),
        ("Cuoi_{date}_{seq:000}", "Cuoi_20261216_007"),
        ("{date}", "20261216"),
        ("{date:yyyyMMdd}", "20261216"),
        ("{date:yyyy-MM-dd}", "2026-12-16"),
        ("{date:yy}", "26"),
        ("{date:yyyy}", "2026"),
        ("{date:MM}", "12"),
        ("{date:dd}", "16"),
        ("{date:HH}", "10"),
        ("{date:mm}", "30"),
        ("{date:ss}", "45"),
        ("{date:HHmmss}", "103045"),
        ("{date:HH:mm}", "10_30"),
        ("{date:dd/MM}", "16_12"),
        ("{date:Năm yyyy}", "Năm 2026"),
        ("{date:y M d}", "y M d"),
        ("{date:}", "_"),
        ("{seq}", "007"),
        ("{seq:0}", "7"),
        ("{seq:00}", "07"),
        ("{seq:0000}", "0007"),
        ("{seq:1}", "7"),
        ("{seq:5}", "00007"),
        ("{seq:05}", "00007"),
        ("{seq:10}", "0000000007"),
        ("{camera}", "X-T5"),
        ("{camera}/{original}", "X-T5_DSC0001"),
        ("{preset}", "Web"),
        ("{rating}", "4"),
        ("{rating}sao_{preset}_{camera}", "4sao_Web_X-T5"),
        ("{{original}}", "{original}"),
        ("{{{original}}}", "{DSC0001}"),
        ("a}}b{{c", "a}b{c"),
        ("plain", "plain"),
        ("Đám cưới {seq:00}", "Đám cưới 07"),
        ("a.b.c", "a.b.c"),
        (" lead", " lead"),
        ("trail ", "trail"),
        ("trail.", "trail"),
        ("trail. . .", "trail"),
        (".hidden", ".hidden"),
        ("...", "_"),
        (" ", "_"),
        ("", "_"),
        ("\t", "_"),
        ("a\nb", "a_b"),
        ("\\", "_"),
        ("/", "_"),
        (":", "_"),
        ("*", "_"),
        ("?", "_"),
        ("\"", "_"),
        ("<", "_"),
        (">", "_"),
        ("|", "_"),
        ("..\\..\\x", ".._.._x"),
        ("CON", "CON_"),
        ("con", "con_"),
        ("PRN", "PRN_"),
        ("AUX", "AUX_"),
        ("NUL", "NUL_"),
        ("COM1", "COM1_"),
        ("com9", "com9_"),
        ("LPT1", "LPT1_"),
        ("Lpt9", "Lpt9_"),
        ("CON ", "CON_"),
        ("CON.", "CON_"),
        ("CON.backup", "CON_.backup"),
        ("COM0", "COM0"),
        ("COM10", "COM10"),
        ("CONSOLE", "CONSOLE"),
        ("xCON", "xCON"),
    ];
    for (template, expected) in by_template {
        assert_eq!(render(template, &ctx()), *expected, "template {template:?}");
    }

    let by_original: &[(&str, &str)] = &[
        ("CON", "CON_"),
        ("nul", "nul_"),
        ("a<b>", "a_b_"),
        ("name.", "name"),
        ("😀", "😀"),
        ("{seq}", "{seq}"),                            // values are not re-parsed
        ("Lo\u{31b}\u{301}p 12A1", "L\u{1edb}p 12A1"), // NFD → NFC
    ];
    for (original, expected) in by_original {
        assert_eq!(
            render("{original}", &stem(original)),
            *expected,
            "original {original:?}"
        );
    }
    assert_eq!(
        render(
            "Lo\u{31b}\u{301}p 12A1 {seq:00}",
            &NameContext { seq: 3, ..ctx() }
        ),
        "L\u{1edb}p 12A1 03"
    );

    let none = NameContext {
        camera: None,
        preset: None,
        ..ctx()
    };
    assert_eq!(render("a{camera}{preset}b", &none), "ab");
    assert_eq!(render("{camera}", &none), "_");
}

// TC-UNIT-EXP-004
#[test]
fn exp_004_sequence_overflow_and_dates() {
    let big = NameContext {
        seq: 12_000,
        ..ctx()
    };
    assert_eq!(render("{seq:0000}", &big), "12000");
    assert_eq!(render("{seq:2}", &big), "12000");

    let no_capture = NameContext {
        capture_time_ms: None,
        mtime_ms: 951_782_400_000, // 2000-02-29T00:00:00Z
        ..ctx()
    };
    assert_eq!(render("{date}", &no_capture), "20000229");

    let before_epoch = NameContext {
        capture_time_ms: Some(-1),
        ..ctx()
    };
    assert_eq!(
        render("{date:yyyyMMddHHmmss}", &before_epoch),
        "19691231235959"
    );

    // Local time of the machine: the offset is supplied by the caller.
    let hanoi = NameGenerator::new(|_| 7 * 3600);
    let late = NameContext {
        capture_time_ms: Some(T + 10 * 3_600_000),
        ..ctx()
    };
    assert_eq!(
        hanoi.render("{date}_{date:HHmm}", &late, Path::new("/out"), "jpg"),
        Ok("20261217_0330".into())
    );
}

// TC-UNIT-EXP-004
#[test]
fn exp_004_bad_tokens_are_rejected() {
    for (template, reason) in [
        ("{lớp}", "unknown_token"),
        ("{text:a}", "unknown_token"),
        ("{original:1}", "unknown_token"),
        ("{seq:x}", "unknown_token"),
        ("{", "unbalanced"),
        ("}", "unbalanced"),
        ("{original", "unbalanced"),
        ("{ori{seq}", "unbalanced"),
    ] {
        let err = utc()
            .render(template, &ctx(), Path::new("/out"), "jpg")
            .expect_err(template);
        assert_eq!(
            (err.path.as_str(), err.reason),
            ("/filenameTemplate", reason)
        );
    }
}

// TC-UNIT-EXP-004
#[test]
fn exp_004_path_length_limit() {
    let dir = format!("/{}", "d".repeat(228)); // 229 characters: 1 unit left
    let name = utc()
        .render("{original}", &ctx(), Path::new(&dir), "jpg")
        .unwrap_or_default();
    assert_eq!(name, "D");
}

// TC-UNIT-EXP-004
#[test]
fn exp_004_long_names_are_cut_by_utf16_units() {
    let dir = format!("/{}", "d".repeat(199));
    // 30 units left; each emoji is a surrogate pair, so only 15 fit.
    let name = utc()
        .render(
            "{original}",
            &stem(&"😀".repeat(50)),
            Path::new(&dir),
            "jpg",
        )
        .unwrap_or_default();
    assert_eq!(name, "😀".repeat(15));
    // NFD input is composed before it is counted and cut.
    let name = utc()
        .render(
            "{original}",
            &stem(&"e\u{301}".repeat(50)),
            Path::new(&dir),
            "jpg",
        )
        .unwrap_or_default();
    assert_eq!(name, "é".repeat(30));
}

// TC-UNIT-EXP-004
#[test]
fn exp_004_too_long_directory_or_literal() {
    let dir = format!("/{}", "d".repeat(235));
    let literal = "l".repeat(200);
    for (dir, template) in [
        (dir.as_str(), "{original}"),
        (
            "/a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p/q/r/s/t/u/v/w",
            literal.as_str(),
        ),
    ] {
        let err = utc()
            .render(template, &ctx(), Path::new(dir), "jpg")
            .expect_err(template);
        assert_eq!(err.reason, "path_too_long");
    }
}

/// Temporary directory removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(files: &[&str]) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "literaw-naming-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&p).expect("temp dir");
        for f in files {
            std::fs::write(p.join(f), b"x").expect("temp file");
        }
        Self(p)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn used(name: &str) -> Resolution {
    Resolution::Use(name.into())
}

fn two(g: &mut NameGenerator, dir: &Path, mode: Overwrite) -> [Resolution; 2] {
    [(), ()].map(|()| g.resolve(dir, "A", "jpg", mode).expect("resolve"))
}

// TC-INT-IO-011
#[test]
fn io_011_rename_skip_ask() {
    let dir = Dir::new(&["A.jpg", "A-1.jpg"]);
    assert_eq!(
        two(&mut utc(), &dir.0, Overwrite::Rename),
        [used("A-2.jpg"), used("A-3.jpg")]
    );
    assert_eq!(
        two(&mut utc(), &dir.0, Overwrite::Skip),
        [Resolution::Skip, Resolution::Skip]
    );

    let mut g = utc();
    let ask = Resolution::Ask {
        candidate: "A.jpg".into(),
    };
    // Asking reserves nothing: both sources are asked until the user answers.
    assert_eq!(two(&mut g, &dir.0, Overwrite::Ask), [ask.clone(), ask]);
    // "Overwrite" + "apply to all": only the first source may replace the file on disk.
    assert_eq!(g.overwrite(&dir.0, "A", "jpg"), Ok(used("A.jpg")));
    assert_eq!(g.overwrite(&dir.0, "A", "jpg"), Ok(used("A-2.jpg")));
    // A name already given to this job is renamed, never asked about.
    assert_eq!(
        g.resolve(&dir.0, "A", "jpg", Overwrite::Ask),
        Ok(used("A-3.jpg"))
    );
    // Nothing on disk was touched.
    assert_eq!(std::fs::read(dir.0.join("A.jpg")).expect("read"), b"x");
}

// TC-INT-IO-011
#[test]
fn io_011_job_names_case_and_nfc() {
    // Upper case and NFD on disk still conflict.
    let dir = Dir::new(&["PHOTO.JPG", "Lo\u{31b}\u{301}p.jpg"]);
    let mut g = utc();
    let mut rename = |name: &str| g.resolve(&dir.0, name, "jpg", Overwrite::Rename);
    assert_eq!(rename("photo"), Ok(used("photo-1.jpg")));
    assert_eq!(rename("L\u{1edb}p"), Ok(used("L\u{1edb}p-1.jpg")));
    assert_eq!(rename("new"), Ok(used("new.jpg")));
    assert_eq!(rename("NEW"), Ok(used("NEW-1.jpg")));
    assert_eq!(rename("new-1"), Ok(used("new-1-1.jpg")));
    // Another format is another file.
    assert_eq!(
        g.resolve(&dir.0, "photo", "png", Overwrite::Rename),
        Ok(used("photo.png"))
    );
}

// TC-INT-IO-011
#[test]
fn io_011_missing_and_unreadable_destination() {
    let dir = Dir::new(&["file"]);
    let mut g = utc();
    // The export subfolder may not exist yet.
    assert_eq!(
        g.resolve(&dir.0.join("Xuat"), "A", "jpg", Overwrite::Skip),
        Ok(used("A.jpg"))
    );
    // A destination that cannot be listed is an error, not an empty directory.
    let err = g
        .resolve(&dir.0.join("file"), "A", "jpg", Overwrite::Rename)
        .expect_err("not a directory");
    assert_eq!(
        (err.path.as_str(), err.reason),
        ("/destination", "unreadable")
    );
}

// TC-INT-IO-011
#[test]
fn io_011_name_exhausted() {
    let dir = Dir::new(&[]);
    let mut g = utc();
    for _ in 0..10_000 {
        g.resolve(&dir.0, "A", "jpg", Overwrite::Rename)
            .expect("free name");
    }
    let err = g
        .resolve(&dir.0, "A", "jpg", Overwrite::Rename)
        .expect_err("exhausted");
    assert_eq!(err.reason, "name_exhausted");
}
