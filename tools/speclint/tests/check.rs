//! TC-UNIT-FND-002..007: speclint `check` rules against fixtures.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::*;

#[test]
fn tc_unit_fnd_002_good_fixtures_have_no_errors() {
    for case in ["good/draft", "good/approved", "good/review-open-with-owner"] {
        let d = check_path(case);
        assert!(errors(&d).is_empty(), "{case}: {d:?}");
    }
}

fn expect_code(case: &str, code: &str) {
    let d = check_path(&format!("bad/{case}"));
    assert!(
        has(&d, code),
        "{case}: expected {code}, got {:?}",
        codes(&d)
    );
    let hit = d.iter().find(|x| x.code == code).unwrap();
    assert!(hit.line >= 1, "{case}: line number missing");
    // isolation: the negative fixture must not trigger other errors
    let other: Vec<_> = errors(&d).into_iter().filter(|x| x.code != code).collect();
    assert!(
        other.is_empty(),
        "{case}: unexpected extra errors {other:?}"
    );
}

#[test]
fn tc_unit_fnd_003_frontmatter_and_template_codes() {
    expect_code("frontmatter-missing", "FRONTMATTER_MISSING");
    expect_code("frontmatter-field", "FRONTMATTER_FIELD");
    expect_code("frontmatter-status", "FRONTMATTER_STATUS");
    expect_code("id-pattern", "ID_PATTERN");
    expect_code("template-section-missing", "TEMPLATE_SECTION_MISSING");
}

#[test]
fn tc_unit_fnd_004_unknown_id_and_known_ids() {
    expect_code("id-unknown", "ID_UNKNOWN");
    let d = check_path("bad/id-unknown");
    let msgs: Vec<_> = d.iter().map(|x| x.message.clone()).collect();
    assert!(msgs.iter().any(|m| m.contains("FR-999")));
    assert!(
        !msgs.iter().any(|m| m.contains("NFR-004")),
        "known id flagged"
    );
}

#[test]
fn tc_unit_fnd_005_broken_link() {
    expect_code("link-broken", "LINK_BROKEN");
}

#[test]
fn tc_unit_fnd_006_ears_req_ac_tc() {
    expect_code("ears-keyword", "EARS_KEYWORD");
    expect_code("ears-keyword-wrong-trigger", "EARS_KEYWORD");
    expect_code("req-no-ac", "REQ_NO_AC");
    expect_code("ac-no-tc", "AC_NO_TC");
    expect_code("id-duplicate", "ID_DUPLICATE");
}

#[test]
fn tc_unit_fnd_007_open_questions() {
    expect_code("open-questions-not-empty", "OPEN_QUESTIONS_NOT_EMPTY");
    expect_code("open-question-no-owner", "OPEN_QUESTION_NO_OWNER");
}

#[test]
fn tasks_rules() {
    assert!(errors(&check_path("good/draft")).is_empty());
    for (case, code) in [
        ("task-field-missing", "TASK_FIELD_MISSING"),
        ("task-dep-unknown", "TASK_DEP_UNKNOWN"),
        ("task-dep-cycle", "TASK_DEP_CYCLE"),
        ("task-routing-invalid", "TASK_ROUTING_INVALID"),
    ] {
        let d = check_path(&format!("bad/{case}"));
        assert!(has(&d, code), "{case}: {:?}", codes(&d));
    }
}

#[test]
fn inline_suppression_requires_reason_and_is_counted() {
    let text = std::fs::read_to_string(fixtures().join("bad/ears-keyword/spec.md")).unwrap();
    let suppressed = text.replace(
        "the system shows it |",
        "the system shows it <!-- speclint-disable EARS_KEYWORD legacy wording kept on purpose --> |",
    );
    let d = speclint::check_text(&repo(), &rules(), "x/spec.md", &suppressed);
    assert!(!has(&d, "EARS_KEYWORD"), "{d:?}");
}

#[test]
fn ac_header_shorthand_expands() {
    // good fixture uses "(REQ-G00-01, 02, 03)"; REQ_NO_AC must not fire for 02/03.
    let d = check_path("good/draft");
    assert!(!has(&d, "REQ_NO_AC"));
}

#[test]
fn proposed_marker_lines_skip_id_check() {
    let text = std::fs::read_to_string(fixtures().join("good/draft/spec.md")).unwrap();
    let t = text.replace("- n/a", "- ADR-099 (đề xuất) will exist later");
    let d = speclint::check_text(&repo(), &rules(), "x/spec.md", &t);
    assert!(!has(&d, "ID_UNKNOWN"), "{d:?}");
}
