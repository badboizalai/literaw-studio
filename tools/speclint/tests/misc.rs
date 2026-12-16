//! ci-lint (TC-UNIT-FND-001), rtm (TC-UNIT-FND-008/009), locked (TC-INT-FND-004), CLI exit codes.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::*;
use std::process::Command;

#[test]
fn tc_unit_fnd_001_ci_lint() {
    let root = repo();
    let ok = speclint::ci_lint(&root, &fixtures().join("ci/good"));
    assert!(ok.is_empty(), "{ok:?}");
    for c in ["ci/bad-stable", "ci/bad-explicit"] {
        let d = speclint::ci_lint(&root, &fixtures().join(c));
        assert!(has(&d, "CI_TOOLCHAIN_UNPINNED"), "{c}: {d:?}");
        assert!(d[0].line >= 1);
    }
}

fn rtm_root() -> std::path::PathBuf {
    fixtures().join("rtm/repo")
}

#[test]
fn tc_unit_fnd_008_rtm_warn_vs_enforce() {
    let r = speclint::rtm(&rtm_root(), &rules(), Some(speclint::RtmMode::Warn));
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.code == "RTM_FR_UNMAPPED" && d.message.contains("FR-002")),
        "{:?}",
        r.diagnostics
    );
    assert!(
        !r.diagnostics
            .iter()
            .any(|d| d.message.contains("FR-001") && d.code == "RTM_FR_UNMAPPED")
    );
    assert!(
        !r.diagnostics.iter().any(|d| d.message.contains("FR-003")),
        "S/v1 must not be required"
    );
    assert_eq!(r.exit_code(), 0);
    let r = speclint::rtm(&rtm_root(), &rules(), Some(speclint::RtmMode::Enforce));
    assert_ne!(r.exit_code(), 0);
}

#[test]
fn tc_unit_fnd_009_rtm_tc_missing_and_markdown() {
    let r = speclint::rtm(&rtm_root(), &rules(), Some(speclint::RtmMode::Warn));
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.code == "RTM_TC_MISSING" && d.message.contains("TC-UNIT-GOOD-003")),
        "{:?}",
        r.diagnostics
    );
    assert!(
        !r.diagnostics
            .iter()
            .any(|d| d.code == "RTM_TC_MISSING" && d.message.contains("TC-UNIT-GOOD-001"))
    );
    assert!(r.markdown.contains("@generated"));
    assert!(
        r.markdown.contains("| FR-001 | Mở RAW | SPEC-G00 |"),
        "{}",
        r.markdown
    );
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let st = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .status()
        .unwrap();
    assert!(st.success(), "git {args:?}");
}

fn locked_repo(status: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let sp = d.path().join("specs/features/SPEC-G00-x");
    std::fs::create_dir_all(&sp).unwrap();
    let text = std::fs::read_to_string(fixtures().join("good/draft/spec.md"))
        .unwrap()
        .replace("status: Draft", &format!("status: {status}"));
    std::fs::write(sp.join("spec.md"), text).unwrap();
    git(d.path(), &["init", "-q", "-b", "main"]);
    git(d.path(), &["add", "."]);
    git(d.path(), &["commit", "-q", "-m", "base"]);
    git(d.path(), &["checkout", "-q", "-b", "feat"]);
    std::fs::write(
        sp.join("spec.md"),
        std::fs::read_to_string(sp.join("spec.md")).unwrap() + "\nedit\n",
    )
    .unwrap();
    git(d.path(), &["commit", "-qam", "edit"]);
    d
}

#[test]
fn tc_int_fnd_004_locked_spec_needs_chg() {
    let d = locked_repo("Approved");
    let r = speclint::locked(d.path(), "main");
    assert!(has(&r, "SPEC_LOCKED"), "{r:?}");
    // add CHG referencing the spec
    let chg = d.path().join("specs/changes/CHG-0001-x");
    std::fs::create_dir_all(&chg).unwrap();
    std::fs::write(
        chg.join("proposal.md"),
        "---\nid: CHG-0001\ntitle: t\nspec: SPEC-G00\nstatus: Draft\nowner: tl\n---\n# x\n",
    )
    .unwrap();
    git(d.path(), &["add", "."]);
    git(d.path(), &["commit", "-qm", "chg"]);
    assert!(speclint::locked(d.path(), "main").is_empty());
}

#[test]
fn tc_int_fnd_004_draft_spec_is_editable() {
    let d = locked_repo("Draft");
    assert!(speclint::locked(d.path(), "main").is_empty());
}

#[test]
fn cli_exit_codes() {
    let bin = env!("CARGO_BIN_EXE_speclint");
    let root = repo();
    let ok = Command::new(bin)
        .args([
            "--root",
            root.to_str().unwrap(),
            "check",
            fixtures().join("good/draft").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        ok.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ok.stdout)
    );
    let bad = Command::new(bin)
        .args([
            "--root",
            root.to_str().unwrap(),
            "check",
            fixtures().join("bad").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_ne!(bad.status.code(), Some(0));
    let out = String::from_utf8_lossy(&bad.stdout);
    assert!(
        out.contains("FRONTMATTER_FIELD") && out.contains("spec.md:"),
        "{out}"
    );
    let gh = Command::new(bin)
        .args([
            "--root",
            root.to_str().unwrap(),
            "check",
            "--format",
            "github",
            fixtures().join("bad/link-broken").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&gh.stdout).contains("::error file="));
}
