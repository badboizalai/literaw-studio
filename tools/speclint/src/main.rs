//! speclint CLI. Exit code 0 = no errors, 1 = errors, 2 = usage/IO problem.
use speclint::{Diagnostic, Level, Profile, RtmMode, Rules};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: speclint [--root DIR] [--rules FILE] <command>\n\
  check [PATH...] [--format text|json|github]   (default PATH: specs)\n\
  rtm [--mode warn|enforce] [--emit FILE]\n\
  models [--lock FILE] [--schema FILE] [--licenses DIR] [--profile dev|release] [--emit FILE]\n\
  models migrate-v2 [--lock FILE] [--out FILE]\n\
  locked --base REF\n\
  ci-lint [DIR]";

fn print(d: &[Diagnostic], fmt: &str) {
    match fmt {
        "json" => println!("{}", serde_json::to_string_pretty(d).unwrap_or_default()),
        "github" => {
            for x in d {
                let kind = if x.level == Level::Error {
                    "error"
                } else {
                    "warning"
                };
                println!(
                    "::{kind} file={},line={},title={}::{}",
                    x.file.display(),
                    x.line,
                    x.code,
                    x.message
                );
            }
        }
        _ => {
            for x in d {
                let lv = if x.level == Level::Error {
                    "error"
                } else {
                    "warn"
                };
                println!(
                    "{}:{}: {lv}[{}] {}",
                    x.file.display(),
                    x.line,
                    x.code,
                    x.message
                );
            }
        }
    }
    let (e, w) = (
        d.iter().filter(|x| x.level == Level::Error).count(),
        d.iter().filter(|x| x.level == Level::Warn).count(),
    );
    eprintln!("speclint: {e} error(s), {w} warning(s)");
}

#[allow(clippy::too_many_lines)]
fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut root = PathBuf::from(".");
    let mut rules_file: Option<PathBuf> = None;
    let take = |name: &str, args: &mut Vec<String>| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        if i + 1 >= args.len() {
            return None;
        }
        let v = args.remove(i + 1);
        args.remove(i);
        Some(v)
    };
    if let Some(v) = take("--root", &mut args) {
        root = PathBuf::from(v);
    }
    if let Some(v) = take("--rules", &mut args) {
        rules_file = Some(PathBuf::from(v));
    }
    let format = take("--format", &mut args).unwrap_or_else(|| "text".into());
    let Some(cmd) = (!args.is_empty()).then(|| args.remove(0)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let local = root.join("tools/speclint/speclint.rules.yaml");
    let rules = match rules_file {
        Some(f) => Rules::from_file(&f),
        None if local.exists() => Rules::from_file(&local),
        None => Rules::embedded(),
    };
    let rules = match rules {
        Ok(r) => r,
        Err(e) => {
            eprintln!("cannot load rules: {e}");
            return ExitCode::from(2);
        }
    };
    let code = |d: &[Diagnostic]| ExitCode::from(u8::from(speclint::has_errors(d)));
    match cmd.as_str() {
        "check" => {
            let paths: Vec<PathBuf> = if args.is_empty() {
                vec![PathBuf::from("specs")]
            } else {
                args.iter().map(PathBuf::from).collect()
            };
            let d = speclint::check(&root, &rules, &paths);
            print(&d, &format);
            code(&d)
        }
        "ci-lint" => {
            let dir = args
                .first()
                .map_or_else(|| root.join(".github/workflows"), PathBuf::from);
            let d = speclint::ci_lint(&root, &dir);
            print(&d, &format);
            code(&d)
        }
        "locked" => {
            let Some(base) = take("--base", &mut args) else {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            };
            let d = speclint::locked(&root, &base);
            print(&d, &format);
            code(&d)
        }
        "rtm" => {
            let mode = take("--mode", &mut args).map(|m| {
                if m == "enforce" {
                    RtmMode::Enforce
                } else {
                    RtmMode::Warn
                }
            });
            let emit = take("--emit", &mut args);
            let r = speclint::rtm(&root, &rules, mode);
            print(&r.diagnostics, &format);
            if let Some(e) = emit
                && let Err(err) = std::fs::write(root.join(&e), &r.markdown)
            {
                eprintln!("cannot write {e}: {err}");
                return ExitCode::from(2);
            }
            ExitCode::from(u8::try_from(r.exit_code()).unwrap_or(1))
        }
        "models" => {
            let lock = take("--lock", &mut args)
                .map_or_else(|| root.join("models/models.lock.json"), PathBuf::from);
            if args.first().is_some_and(|a| a == "migrate-v2") {
                let out = take("--out", &mut args);
                let migrated = std::fs::read_to_string(&lock)
                    .map_err(|e| e.to_string())
                    .and_then(|raw| speclint::migrate_v2(&lock, &raw));
                let (text, d) = match migrated {
                    Ok(x) => x,
                    Err(e) => {
                        eprintln!("cannot migrate {}: {e}", lock.display());
                        return ExitCode::from(2);
                    }
                };
                // Diagnostics go to stderr: stdout carries the migrated lock.
                for x in &d {
                    eprintln!("warn[{}] {}", x.code, x.message);
                }
                match out {
                    Some(o) => {
                        if let Err(err) = std::fs::write(&o, text) {
                            eprintln!("cannot write {o}: {err}");
                            return ExitCode::from(2);
                        }
                    }
                    None => print!("{text}"),
                }
                return ExitCode::SUCCESS;
            }
            let schema = take("--schema", &mut args).map_or_else(
                || root.join("models/models.lock.schema.json"),
                PathBuf::from,
            );
            let lic = take("--licenses", &mut args)
                .map_or_else(|| root.join("models/LICENSES"), PathBuf::from);
            let profile = if take("--profile", &mut args).as_deref() == Some("release") {
                Profile::Release
            } else {
                Profile::Dev
            };
            let emit = take("--emit", &mut args);
            let (d, m) = speclint::models(&lock, &schema, &lic, profile);
            print(&d, &format);
            if let Some(e) = emit
                && let Err(err) =
                    std::fs::write(&e, serde_json::to_string_pretty(&m).unwrap_or_default())
            {
                eprintln!("cannot write {e}: {err}");
                return ExitCode::from(2);
            }
            code(&d)
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
