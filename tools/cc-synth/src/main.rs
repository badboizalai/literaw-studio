//! CLI sinh bộ fixture SYN-CC ra thư mục (mặc định `testdata/color/syn-cc`).
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::{env, process};

use cc_synth::synth::{generate_syn_cc, write_syn_cc};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("testdata/color/syn-cc"), PathBuf::from);
    let bundle = generate_syn_cc()?;
    write_syn_cc(&out_dir, &bundle)?;
    println!(
        "Wrote {} SYN-CC cases to {}",
        bundle.manifest.cases.len(),
        out_dir.display()
    );
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("cc-synth failed: {err}");
        process::exit(1);
    }
}
