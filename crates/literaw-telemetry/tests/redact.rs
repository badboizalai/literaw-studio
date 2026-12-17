#![allow(clippy::case_sensitive_file_extension_comparisons, clippy::unwrap_used)] // tests: exact-case ext asserts, unwrap ok
use literaw_telemetry::redact::{PathField, Redacted, Redactor};
use proptest::prelude::*;
use regex::Regex;
use std::path::Path;

fn r() -> Redactor {
    Redactor::new([7; 16], Some("Hạnh".into()))
}

fn h() -> &'static str {
    "<h:[0-9a-f]{8}>"
}

fn assert_shape(out: &str, pat: &str) {
    let re = Regex::new(&format!("^{}$", pat.replace("{H}", h()))).unwrap();
    assert!(re.is_match(out), "{out:?} !~ {pat}");
}

// TC-UNIT-LOG-001
#[test]
fn table_windows_user_path() {
    let out = r().redact_path(r"C:\Users\Hạnh\Pictures\Cưới 2026\Chị Lan.ARW");
    assert_shape(&out, r"~\\{H}\\{H}\\{H}\.ARW");
}

// TC-UNIT-LOG-001
#[test]
fn table_drive_unc_posix_longpath() {
    let r = r();
    assert_shape(
        &r.redact_path(r"D:\Khach\Studio Mai\IMG_0001.RAF.literaw.json"),
        r"D:\\{H}\\{H}\\{H}\.literaw\.json",
    );
    assert_shape(
        &r.redact_path(r"\\nas01\khach\x.NEF"),
        r"\\\\{H}\\{H}\\{H}\.NEF",
    );
    assert_shape(&r.redact_path("/home/minh/anh/a.CR3"), r"~/{H}/{H}\.CR3");
    assert_eq!(
        r.redact_path(r"\\?\C:\Users\a\b.ARW"),
        r.redact_path(r"C:\Users\a\b.ARW")
    );
}

// TC-UNIT-LOG-001
#[test]
fn table_text_rules() {
    let r = r();
    assert_eq!(
        r.redact_text("mail lan.nguyen@example.com"),
        "mail <redacted:email>"
    );
    assert_eq!(
        r.redact_text("ip 192.168.1.5 and fe80::1"),
        "ip <redacted:ip> and <redacted:ip>"
    );
    assert_eq!(
        r.redact_text("user Hạnh opened"),
        "user <redacted:user> opened"
    );
    let src = "at crates/literaw-raw/src/lib.rs:42 code E0042 v1.2.3";
    assert_eq!(r.redact_text(src), src);
    let out = r.redact_text(r"open C:\Users\Hạnh\a\b.ARW now");
    assert!(!out.contains("Hạnh") && !out.contains("C:"), "{out}");
}

// TC-UNIT-LOG-001
#[test]
fn unicode_whitespace_and_long() {
    let r = r();
    let nfd = "Chi\u{323}\u{0302} Lan"; // NFD-ish
    for name in ["Chị Lan", nfd, "  a b  "] {
        let out = r.redact_path(&format!(r"E:\{name}\f.NEF"));
        assert!(!out.contains("Lan") && !out.contains("a b"), "{out}");
    }
    let long = format!(r"C:\{}\x.RAF", vec!["abcdefghij"; 40].join(r"\"));
    let out = r.redact_path(&long);
    assert!(!out.contains("abcdefghij") && out.ends_with(".RAF"));
}

// TC-UNIT-LOG-001
#[test]
fn wrappers_hide_values() {
    assert_eq!(
        format!("{} {:?}", Redacted("secret"), Redacted("secret")),
        "<redacted> <redacted>"
    );
    let s = PathField(Path::new("/home/minh/anh/a.CR3")).to_string();
    assert!(
        !s.contains("minh") && !s.contains("anh/") && s.ends_with(".CR3"),
        "{s}"
    );
}

fn comp() -> impl Strategy<Value = String> {
    // alphabet avoids a-f/digits so a component cannot match the hex hashes or fixed tokens
    "[g-zà-ỹ ]{3,12}".prop_filter("not blank", |s| s.trim().len() >= 3)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]
    // TC-UNIT-LOG-002
    #[test]
    fn no_component_leaks(
        comps in prop::collection::vec(comp(), 1..=12),
        ext in "[A-Z0-9]{2,4}",
        prefix in prop::sample::select(vec![r"D:\", r"\\", "/home/zz/", "/mnt/q/", "/", r"C:\Users\zz" ]),
    ) {
        let r = Redactor::new([1; 16], None);
        let sep = if prefix.contains('/') { "/" } else { "\\" };
        let mut path = format!("{prefix}{}", comps.join(sep));
        if prefix == r"C:\Users\zz" { path = format!("{prefix}\\{}", comps.join(sep)); }
        path = format!("{path}.{ext}");
        let out = r.redact_path(&path);
        for c in &comps {
            prop_assert!(!out.contains(c.as_str()), "{c:?} leaked in {out:?}");
        }
        let dot_ext = format!(".{ext}");
        prop_assert!(out.ends_with(&dot_ext));
        prop_assert_eq!(&out, &r.redact_path(&path));
    }
}
