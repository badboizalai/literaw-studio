mod download;
mod fixtures;
mod scenario;
mod server;

#[cfg(test)]
mod tests;

use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail, ensure};
use tokio::net::TcpListener;

use fixtures::Fixtures;
use scenario::Scenario;
use server::{App, DEFAULT_VERSION, serve};

const USAGE: &str = "update-mock --port 0 --scenario <id> --keys <dir> --log <file> [--fixtures <dir>] [--version <semver>] [--cut-percent <1..99>]";

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut port = 0_u16;
    let mut scenario = Scenario::Valid;
    let mut keys = None;
    let mut log = None;
    let mut fixtures = None;
    let mut version = DEFAULT_VERSION.to_owned();
    let mut cut_percent = 40;

    while let Some(flag) = args.next() {
        match flag.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--list-scenarios" => {
                println!("{}", Scenario::IDS.join("\n"));
                return Ok(());
            }
            _ => {}
        }
        let argument = args
            .next()
            .with_context(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--port" => port = argument.parse().context("invalid --port")?,
            "--scenario" => scenario = argument.parse()?,
            "--keys" => keys = Some(PathBuf::from(argument)),
            "--log" => log = Some(PathBuf::from(argument)),
            "--fixtures" => fixtures = Some(PathBuf::from(argument)),
            "--version" => {
                semver::Version::parse(&argument).context("invalid --version")?;
                version = argument;
            }
            "--cut-percent" => cut_percent = argument.parse().context("invalid --cut-percent")?,
            _ => bail!("unknown argument: {flag}\n{USAGE}"),
        }
    }
    let keys = keys.context("--keys is required")?;
    let log = log.context("--log is required")?;
    ensure!(
        (1..100).contains(&cut_percent),
        "--cut-percent must be between 1 and 99"
    );

    let fixtures = Fixtures::load(fixtures.as_deref(), &keys)?;
    let listener = TcpListener::bind(("127.0.0.1", port)).await?;
    let port = listener.local_addr()?.port();
    let app = App::new(port, scenario, fixtures, &log, cut_percent)?.with_version(version);
    eprintln!("{}", app.endpoint(scenario));
    println!("{port}");
    io::stdout().flush()?;
    serve(listener, app).await
}
