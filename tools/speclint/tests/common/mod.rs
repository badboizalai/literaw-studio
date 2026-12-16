#![allow(clippy::unwrap_used, clippy::expect_used)]
#![allow(dead_code)]
use speclint::{Diagnostic, Level, Rules};
use std::path::PathBuf;

pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}
pub fn repo() -> PathBuf {
    fixtures().join("repo")
}
pub fn rules() -> Rules {
    Rules::embedded().expect("embedded rules parse")
}
pub fn check_path(rel: &str) -> Vec<Diagnostic> {
    speclint::check(&repo(), &rules(), &[fixtures().join(rel)])
}
pub fn codes(d: &[Diagnostic]) -> Vec<String> {
    d.iter().map(|x| x.code.clone()).collect()
}
pub fn errors(d: &[Diagnostic]) -> Vec<&Diagnostic> {
    d.iter().filter(|x| x.level == Level::Error).collect()
}
pub fn has(d: &[Diagnostic], code: &str) -> bool {
    d.iter().any(|x| x.code == code)
}
