mod cyclonedx;
mod model;
mod policy;
mod render;
mod sources;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result, ensure};
use model::Inventory;

const USAGE: &str = "Usage: notices <check|generate|sbom|validate>
       notices check [INPUTS] [--list]
       notices generate [INPUTS] [--out-dir DIR] [--repo-md FILE] [RELEASE]
       notices sbom [INPUTS] --out-dir DIR [RELEASE]
       notices validate SBOM.cdx.json
INPUTS: [--fixture DIR] [--cargo-about JSON] [--model-lock JSON]
RELEASE: [--version V] [--payload DIR] [--artifact FILE]...
Release time comes from SOURCE_DATE_EPOCH (default 0).";

#[derive(Default)]
struct Options {
    fixture: Option<PathBuf>,
    about: Option<PathBuf>,
    model_lock: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    repo_md: Option<PathBuf>,
    version: Option<PathBuf>,
    payload: Option<PathBuf>,
    artifacts: Vec<PathBuf>,
    list: bool,
}

/// Runs the policy gate; `None` means violations were reported.
fn inventory(options: &Options) -> Result<Option<Inventory>> {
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
        for error in &inventory.errors {
            eprintln!("{error}");
        }
        return Ok(None);
    }
    Ok(Some(inventory))
}

/// RFC 3339 UTC from Unix seconds (Howard Hinnant's civil_from_days).
fn rfc3339(epoch: u64) -> String {
    let (days, secs) = (epoch / 86_400 + 719_468, epoch % 86_400);
    let (era, doe) = (days / 146_097, days % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// Nothing published may name the build machine (REQ-D07-14).
fn leaks(text: &str, root: &str) -> bool {
    let bytes = text.as_bytes();
    let drive = bytes.windows(3).enumerate().any(|(at, part)| {
        part[0].is_ascii_uppercase()
            && part[1] == b':'
            && part[2] == b'\\'
            && (at == 0 || !bytes[at - 1].is_ascii_alphanumeric())
    });
    drive
        || ["/home/", "/Users/", "runneradmin"]
            .iter()
            .any(|banned| text.contains(banned))
        || (root.len() > 1 && text.contains(root))
}

fn write(path: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents).with_context(|| format!("write {}", path.display()))
}

fn publish(options: &Options, inventory: &Inventory, sbom_only: bool) -> Result<()> {
    let repo_md = options.repo_md.as_ref().filter(|_| !sbom_only);
    ensure!(
        options.out_dir.is_some() || repo_md.is_some(),
        "nothing to write: pass --out-dir (or, for generate, --repo-md)"
    );
    let root = env::current_dir()?;
    let inputs = options.fixture.as_deref().unwrap_or(&root);
    let version = match &options.version {
        Some(version) => version.to_str().context("--version is not UTF-8")?,
        None => env!("CARGO_PKG_VERSION"),
    };
    let epoch = match env::var("SOURCE_DATE_EPOCH") {
        Ok(value) => value.parse().context("SOURCE_DATE_EPOCH is not a number")?,
        Err(_) => 0,
    };
    let timestamp = rfc3339(epoch);
    let release = render::Release::new(inventory, inputs, options.fixture.is_some())?;
    let mut outputs = Vec::new();
    if let Some(out) = &options.out_dir {
        if !sbom_only {
            for (name, contents) in release.files(version, &timestamp)? {
                outputs.push((out.join(name), contents));
            }
        }
        let name = format!("literaw-studio-{version}-windows-x64.cdx.json");
        let sbom = cyclonedx::render(
            inventory,
            &cyclonedx::Build {
                version,
                timestamp: &timestamp,
                payload: options.payload.as_deref(),
                artifacts: &options.artifacts,
            },
        )?;
        let checksum = format!("{}  {name}\n", cyclonedx::sha256(sbom.as_bytes()));
        outputs.push((out.join(format!("{name}.sha256")), checksum));
        outputs.push((out.join(name), sbom));
    }
    if let Some(path) = repo_md {
        outputs.push((path.clone(), release.markdown()));
    }
    let root = inputs.canonicalize()?.to_string_lossy().into_owned();
    // Check everything before the first write.
    for (path, contents) in &outputs {
        ensure!(
            !leaks(contents, &root),
            "{}: contains a build machine path",
            path.display()
        );
    }
    // Texts left over from an earlier run must not ship.
    if !sbom_only
        && let Some(out) = &options.out_dir
        && let Ok(entries) = fs::read_dir(out.join("texts"))
    {
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "txt") {
                fs::remove_file(path)?;
            }
        }
    }
    for (path, contents) in &outputs {
        write(path, contents)?;
    }
    Ok(())
}

fn run(command: &str, options: &Options) -> Result<bool> {
    let Some(inventory) = inventory(options)? else {
        return Ok(false);
    };
    if command != "check" {
        publish(options, &inventory, command == "sbom")?;
    } else if options.list {
        let components: Vec<_> = inventory.components.into_values().collect();
        println!("{}", serde_json::to_string_pretty(&components)?);
    }
    Ok(true)
}

fn validate(path: &Path) -> Result<bool> {
    cyclonedx::validate(&sources::json(path)?)?;
    Ok(true)
}

fn report(result: Result<bool>) -> ExitCode {
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let first = args.next();
    let command = match first.as_deref().and_then(|arg| arg.to_str()) {
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some("validate") => {
            let (Some(path), None) = (args.next(), args.next()) else {
                return usage();
            };
            return report(validate(Path::new(&path)));
        }
        Some(command @ ("check" | "generate" | "sbom")) => command,
        _ => return usage(),
    };
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let flag = arg.to_str().unwrap_or_default();
        if flag == "--list" && command == "check" {
            options.list = true;
            continue;
        }
        let Some(value) = args.next().map(PathBuf::from) else {
            return usage();
        };
        let slot = match flag {
            "--fixture" => &mut options.fixture,
            "--cargo-about" => &mut options.about,
            "--model-lock" => &mut options.model_lock,
            "--out-dir" => &mut options.out_dir,
            "--repo-md" => &mut options.repo_md,
            "--version" => &mut options.version,
            "--payload" => &mut options.payload,
            "--artifact" => {
                options.artifacts.push(value);
                continue;
            }
            _ => return usage(),
        };
        *slot = Some(value);
    }
    report(run(command, &options))
}
