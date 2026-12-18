//! T-P13-05 — TC-INT-IO-002 / AC-P13-07 fault-injection harness (5 points × 200).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use literaw_io::sidecar::{
    ORPHAN_TMP_AGE, SIDECAR_SCHEMA_JSON, SidecarDoc, backup_path, sidecar_path, sweep_temp,
    write_atomic,
};
use serde_json::Value;

const V3_MINIMAL: &[u8] = include_bytes!("fixtures/sidecars/v3/minimal.literaw.json");
const V3_FULL: &[u8] = include_bytes!("fixtures/sidecars/v3/full.literaw.json");
const PARAMS_SCHEMA: &str = include_str!(
    "../../../specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json"
);

const FAULT_POINTS: &[&str] = &[
    "before_write_tmp",
    "mid_write",
    "after_write_before_fsync",
    "after_fsync_before_rename",
    "after_rename",
];

const ITERATIONS_PER_POINT: usize = 200;
const FAULT_EXIT_CODE: i32 = 99;
const TARGET_ENV: &str = "LITERAW_FAULT_TARGET";
const MAKE_BAK_ENV: &str = "LITERAW_FAULT_MAKE_BAK";

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("literaw-io-fi-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn validate_fixture(bytes: &[u8]) {
    let val: Value = serde_json::from_slice(bytes).unwrap();
    let _ = SidecarDoc::from_value(val.clone()).unwrap();
    let params: Value = serde_json::from_str(PARAMS_SCHEMA).unwrap();
    let id = params["$id"].as_str().unwrap().to_owned();
    let registry = jsonschema::Registry::new()
        .add(id, params)
        .unwrap()
        .prepare()
        .unwrap();
    let schema: Value = serde_json::from_str(SIDECAR_SCHEMA_JSON).unwrap();
    let validator = jsonschema::options()
        .with_registry(&registry)
        .build(&schema)
        .unwrap();
    let errors: Vec<String> = validator.iter_errors(&val).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

fn list_tmps(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(".~"))
                && p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
        })
        .collect()
}

/// Child entry point invoked by `fault_injection_five_points_x_200`.
#[test]
#[ignore = "invoked as subprocess by fault_injection_five_points_x_200"]
fn fault_injection_child() {
    let target = PathBuf::from(std::env::var_os(TARGET_ENV).unwrap());
    let make_bak = std::env::var_os(MAKE_BAK_ENV).is_some_and(|v| v == "1");
    let _ = write_atomic(&target, V3_FULL, make_bak);
}

// TC-INT-IO-002: 5 fault points × 200 subprocess kills; sidecar is always complete old or new.
#[test]
fn fault_injection_five_points_x_200() {
    validate_fixture(V3_MINIMAL);
    validate_fixture(V3_FULL);
    assert_ne!(V3_MINIMAL, V3_FULL);

    let exe = std::env::current_exe().unwrap();

    for &point in FAULT_POINTS {
        let dir = TempDir::new(point);
        let target = sidecar_path(&dir.path().join("IMG_0001.RAF"));
        let bak = backup_path(&target);

        for iter in 0..ITERATIONS_PER_POINT {
            // Alternate make_bak on the first few iterations to also verify .bak integrity.
            let make_bak = iter % 20 == 0;
            fs::write(&target, V3_MINIMAL).unwrap();
            let _ = fs::remove_file(&bak);

            let output = Command::new(&exe)
                .args(["--exact", "fault_injection_child", "--ignored"])
                .env("LITERAW_FAULT_POINT", point)
                .env(TARGET_ENV, &target)
                .env(MAKE_BAK_ENV, if make_bak { "1" } else { "0" })
                .output()
                .unwrap();
            let status = output.status;

            if cfg!(debug_assertions) {
                assert_eq!(
                    status.code(),
                    Some(FAULT_EXIT_CODE),
                    "point={point} iter={iter} did not exit at fault point: {status}"
                );
            } else {
                assert!(status.success(), "point={point} iter={iter}: {status}");
            }

            let actual = fs::read(&target).unwrap();
            if cfg!(debug_assertions) && point != "after_rename" {
                assert_eq!(
                    actual, V3_MINIMAL,
                    "point={point} iter={iter}: target modified before rename"
                );
            } else {
                assert_eq!(
                    actual, V3_FULL,
                    "point={point} iter={iter}: target does not match new fixture"
                );
            }

            if make_bak && bak.exists() {
                assert_eq!(
                    fs::read(&bak).unwrap(),
                    V3_MINIMAL,
                    "point={point} iter={iter}: .bak corrupted"
                );
            }
        }

        // Verify leftover .tmp files exist before rename, are kept while fresh, and swept once > 24 h.
        let tmps = list_tmps(dir.path());
        if cfg!(debug_assertions) && point != "after_rename" {
            assert_eq!(
                tmps.len(),
                ITERATIONS_PER_POINT,
                "point={point}: expected {ITERATIONS_PER_POINT} orphan tmps, got {}",
                tmps.len()
            );
            if point == "before_write_tmp" {
                assert_eq!(fs::metadata(&tmps[0]).unwrap().len(), 0);
            } else if point == "mid_write" {
                let len = fs::metadata(&tmps[0]).unwrap().len();
                assert!(
                    len > 0 && len < u64::try_from(V3_FULL.len()).unwrap(),
                    "mid_write tmp len={len}"
                );
            }
        } else {
            assert!(tmps.is_empty(), "point={point}: unexpected tmps: {tmps:?}");
        }

        assert_eq!(sweep_temp(dir.path()), 0, "fresh tmps must not be swept");

        let expired = SystemTime::now() - ORPHAN_TMP_AGE - Duration::from_mins(2);
        for tmp in &tmps {
            let f = OpenOptions::new().write(true).open(tmp).unwrap();
            f.set_modified(expired).unwrap();
        }
        assert_eq!(sweep_temp(dir.path()), tmps.len());
        assert!(list_tmps(dir.path()).is_empty());
        assert!(target.is_file());
    }
}
