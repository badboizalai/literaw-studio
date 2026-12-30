use std::env;
use std::ffi::OsStr;
use std::process::ExitCode;

const USAGE: &str = "Usage: notices <check|generate>";

fn main() -> ExitCode {
    match env::args_os().nth(1).as_deref().and_then(OsStr::to_str) {
        Some("--help" | "-h") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(command @ ("check" | "generate")) => {
            eprintln!("notices {command}: not implemented");
            ExitCode::FAILURE
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
