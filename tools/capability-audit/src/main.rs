use std::{fs, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let root = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("crates/literaw-app"), PathBuf::from);
    let read = |p: &str| fs::read_to_string(root.join(p));
    let (Ok(m), Ok(b), Ok(c)) = (
        read("src/ipc/mod.rs"),
        read("build.rs"),
        read("capabilities/main.json"),
    ) else {
        eprintln!(
            "capability-audit: không đọc được tệp dưới {}",
            root.display()
        );
        return ExitCode::from(2);
    };
    match capability_audit::audit(&m, &b, &c) {
        Ok(v) if v.is_empty() => {
            println!("capability-audit: OK");
            ExitCode::SUCCESS
        }
        Ok(v) => {
            for x in v {
                eprintln!("VIOLATION: {x}");
            }
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("capability-audit: {e}");
            ExitCode::from(2)
        }
    }
}
