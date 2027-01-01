//! CLI for generating and validating trend preset candidates (SPEC-L04 T-L04-08).

use std::env;
use std::path::PathBuf;

use anyhow::{Result, bail};
use pack_build::{build_all_candidates, validate_candidate, write_all_candidates};

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "check".to_owned());
    let repo_root = args.next().map_or_else(
        || env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        PathBuf::from,
    );

    match cmd.as_str() {
        "generate" => {
            let count = write_all_candidates(&repo_root)?;
            println!("generated {count} candidate presets in content/trend/presets/");
        }
        "check" => {
            let candidates = build_all_candidates(&repo_root)?;
            for preset in &candidates {
                validate_candidate(preset)?;
            }
            println!("validated {} candidate presets OK", candidates.len());
        }
        other => bail!("unknown command '{other}'; expected 'generate' or 'check'"),
    }
    Ok(())
}
