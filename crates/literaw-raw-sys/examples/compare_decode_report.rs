//! `compare_decode_report A.json B.json` — exit 0 when core fields are identical, 1 on `XPLAT_MISMATCH`.

#[path = "common/compare.rs"]
mod compare;

use std::process::ExitCode;

fn load(p: &str) -> Result<serde_json::Value, String> {
    let text = std::fs::read_to_string(p).map_err(|e| format!("read {p}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("parse {p}: {e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [a, b] = args.as_slice() else {
        eprintln!("usage: compare_decode_report <left.json> <right.json>");
        return ExitCode::from(2);
    };
    let (left, right) = match (load(a), load(b)) {
        (Ok(l), Ok(r)) => (l, r),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let diffs = compare::compare(&left, &right);
    if diffs.is_empty() {
        println!("OK: 0 differences");
        ExitCode::SUCCESS
    } else {
        for d in &diffs {
            println!(
                "XPLAT_MISMATCH {} :: {} :: {} != {}",
                d.file, d.field, d.left, d.right
            );
        }
        println!("{} differences", diffs.len());
        ExitCode::FAILURE
    }
}
