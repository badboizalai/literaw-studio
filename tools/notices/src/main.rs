mod model;
mod policy;
mod sources;

use std::{
    env,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::Result;
use model::Inventory;

const USAGE: &str = "Usage: notices <check|generate>\n       notices check [--fixture DIR] [--cargo-about JSON] [--model-lock JSON] [--list]";

#[derive(Default)]
struct Check {
    fixture: Option<PathBuf>,
    about: Option<PathBuf>,
    model_lock: Option<PathBuf>,
    list: bool,
}

fn check(options: &Check) -> Result<bool> {
    let root = env::current_dir()?;
    let fixture = options.fixture.as_deref();
    let inputs = fixture.unwrap_or(&root);
    let mut inventory = Inventory::default();
    let manifest = if fixture.is_some() {
        inputs.join("THIRD_PARTY.toml")
    } else {
        inputs.join("third_party/THIRD_PARTY.toml")
    };
    let overrides = sources::toml::collect(&manifest, &mut inventory)?;
    sources::cargo::collect(
        inputs,
        fixture.is_some(),
        options.about.as_deref(),
        &overrides,
        &mut inventory,
    )?;
    sources::npm::collect(inputs, fixture.is_some(), &overrides, &mut inventory)?;
    sources::models::collect(
        inputs,
        fixture.is_some(),
        options.model_lock.as_deref(),
        &mut inventory,
    )?;
    if !inventory.errors.is_empty() {
        for error in inventory.errors {
            eprintln!("{error}");
        }
        return Ok(false);
    }
    if options.list {
        let components: Vec<_> = inventory.components.into_values().collect();
        println!("{}", serde_json::to_string_pretty(&components)?);
    }
    Ok(true)
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some("generate") => {
            eprintln!("notices generate: not implemented");
            return ExitCode::FAILURE;
        }
        Some("check") => {}
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    let mut options = Check::default();
    while let Some(arg) = args.next() {
        let slot = match arg.to_str() {
            Some("--list") => {
                options.list = true;
                continue;
            }
            Some("--fixture") => &mut options.fixture,
            Some("--cargo-about") => &mut options.about,
            Some("--model-lock") => &mut options.model_lock,
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        };
        let Some(value) = args.next() else {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        };
        *slot = Some(Path::new(&value).to_path_buf());
    }
    match check(&options) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}
