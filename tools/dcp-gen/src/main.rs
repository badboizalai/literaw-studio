//! CLI emitting synthetic DCP-SYN valid and malformed fixtures to a directory.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::{env, fs, io, process};

use dcp_gen::{dcp_syn_malformed, dcp_syn_valid};

fn run() -> io::Result<()> {
    let out_dir = env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("dcp-syn-out"), PathBuf::from);
    let valid_dir = out_dir.join("valid");
    let bad_dir = out_dir.join("malformed");
    fs::create_dir_all(&valid_dir)?;
    fs::create_dir_all(&bad_dir)?;

    for (name, bytes) in dcp_syn_valid() {
        fs::write(valid_dir.join(name), bytes)?;
    }
    for (name, bytes) in dcp_syn_malformed() {
        fs::write(bad_dir.join(name), bytes)?;
    }
    println!("Wrote DCP-SYN fixtures to {}", out_dir.display());
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("dcp-gen failed: {err}");
        process::exit(1);
    }
}
