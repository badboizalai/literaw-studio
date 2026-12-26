//! `libraw-oracle <dir|file>... [-o report.html]`

use std::path::PathBuf;
use std::process::ExitCode;

const EXTENSIONS: [&str; 9] = [
    "raf", "arw", "cr2", "cr3", "nef", "nrw", "rw2", "orf", "dng",
];

fn main() -> ExitCode {
    let mut out = PathBuf::from("target/libraw-oracle.html");
    let mut files = Vec::new();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-o" {
            let Some(path) = args.next() else {
                return usage("-o needs a path");
            };
            out = path.into();
            continue;
        }
        let path = PathBuf::from(arg);
        match std::fs::read_dir(&path) {
            Ok(dir) => files.extend(dir.flatten().map(|e| e.path()).filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
            })),
            Err(_) => files.push(path),
        }
    }
    if files.is_empty() {
        return usage("no RAW files");
    }
    // Never overwrite a non-report, e.g. a RAW given right after `-o`.
    if out.extension().is_none_or(|e| e != "html") {
        return usage("the report path must end in .html");
    }
    files.sort();
    let results: Vec<_> = files
        .iter()
        .map(|p| {
            let name = p.file_name().unwrap_or(p.as_os_str()).to_string_lossy();
            eprintln!("{name}");
            (name.into_owned(), libraw_oracle::compare(p))
        })
        .collect();
    if let Err(e) = std::fs::write(&out, libraw_oracle::html(&results)) {
        eprintln!("cannot write {}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    println!("report: {}", out.display());
    ExitCode::SUCCESS
}

fn usage(problem: &str) -> ExitCode {
    eprintln!("{problem}\nusage: libraw-oracle <dir|file>... [-o report.html]");
    ExitCode::from(2)
}
