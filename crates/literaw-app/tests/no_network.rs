//! SPEC-F06 T-F06-13 (REQ-F06-12, AC-F06-07): with consent off, the log/crash/diagnostics flow
//! opens no connection, and nothing it writes holds PII.
#![allow(clippy::unwrap_used, clippy::expect_used)] // tests

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, SystemTime};

use literaw_app::commands::diagnostics::{FrontendLevel, FrontendLog, create_bundle};
use literaw_app::privacy::PrivacyState;
use literaw_core::settings::{Settings, SettingsStore};
use literaw_telemetry::bundle::BundleInput;
use literaw_telemetry::crash::CrashLedger;
use literaw_telemetry::init::{LogOptions, build_subscriber};
use literaw_telemetry::panic::{PanicContext, SystemSummary, install_panic_hook};
use literaw_telemetry::redact::{PathField, Redactor};
use literaw_telemetry::writer::SystemClock;

const FLOW_DIR: &str = "LITERAW_NO_NETWORK_DIR";
const CONTROL: &str = "LITERAW_NO_NETWORK_CONTROL";
const USER: &str = "minhnguyen";
const SECRETS: &[&str] = &[
    USER,
    "Hạnh",
    "Chị Lan",
    "Cưới",
    "khachhang",
    "lan@example.com",
    "192.168.1.5",
    "SECRET-KEY",
];

fn redactor() -> Redactor {
    Redactor::new([7; 16], Some(USER.into()))
}

/// Every log/crash path of the app, fed with PII, writing under `root`.
fn run_flow(root: &Path) {
    let (logs, crash, out) = (root.join("logs"), root.join("crash"), root.join("out"));
    fs::create_dir_all(&out).unwrap();
    let ledger = CrashLedger::new(crash.clone());
    ledger.record_start(SystemTime::now()).unwrap();

    let (subscriber, handle) = build_subscriber(LogOptions {
        logs_dir: logs.clone(),
        directive: None,
        console: false,
        clock: Arc::new(SystemClock),
        redactor: redactor(),
    })
    .unwrap();
    tracing::subscriber::with_default(subscriber, || {
        // Layer 1: a path with spaces and Vietnamese names.
        let photo = Path::new(r"C:\Users\Hạnh\Pictures\Cưới\Chị Lan.ARW");
        tracing::info!(file = %PathField(photo), "open");
        // Layer 2 only. shortcut: no spaces, `redact_text` stops a free-text path at one.
        tracing::warn!(r"failed D:\khachhang\a.ARW \\nas01\khachhang\x.NEF for lan@example.com");
        FrontendLog::default().record(
            Instant::now(),
            FrontendLevel::Error,
            "fetch /home/minhnguyen/khachhang/a.CR3 from 192.168.1.5",
            None,
        );
    });
    drop(handle); // joins the writer thread, so the log is on disk

    install_panic_hook(PanicContext {
        crash_dir: crash.clone(),
        system: SystemSummary {
            app_version: "0.1.0".into(),
            build: "test".into(),
            api_version: "1".into(),
            safe_mode: false,
            os: "Windows 11".into(),
            cpu: "cpu".into(),
            ram_bucket_gb: 16,
            gpu: None,
            gpu_driver: Some("31.0.15.5222".into()),
            backend: None,
            locale: "vi-VN".into(),
        },
        redactor: redactor(),
        recent_log: Arc::new(|| vec!["opened /home/minhnguyen/khachhang/a.CR3".to_owned()]),
    });
    let joined =
        std::thread::spawn(|| panic!(r"bad D:\khachhang\b.CR3 for lan@example.com")).join();
    assert!(joined.is_err());

    assert!(!ledger.pending().unwrap().is_empty());
    create_bundle(
        &BundleInput {
            logs_dir: logs,
            crash_dir: crash,
            app_version: "0.1.0".into(),
            system: serde_json::json!({ "gpu_driver": "31.0.15.5222" }),
            settings: serde_json::json!({
                "paths": { "cache_dir": r"D:\khachhang\cache" },
                "license": { "key": "SECRET-KEY" },
            }),
            redactor: redactor(),
            include_minidump: false,
        },
        out.to_str().unwrap(),
    )
    .unwrap();
    ledger.record_clean_exit().unwrap();
}

/// Runs only as the child process of the test below; a no-op otherwise.
#[test]
fn flow_child() {
    if std::env::var_os(CONTROL).is_some() {
        // Proves the proxy canary sees a real client. The request itself must fail.
        let _ = reqwest::blocking::get("http://literaw.invalid/");
    } else if let Some(dir) = std::env::var_os(FLOW_DIR) {
        let root = Path::new(&dir);
        // TC-INT-TEL-001: even a build with a destination starts with both purposes off.
        let settings = Arc::new(SettingsStore::load(root.join("settings.json")));
        let privacy = PrivacyState::open(settings, Some("https://test-key@literaw.invalid/1"));
        let status = privacy.status();
        assert!(status.crash_available);
        assert!(!status.crash && !status.telemetry);
        run_flow(root);
        assert!(!privacy.status().crash);
    }
}

/// Re-runs this binary with every proxy variable pointing at a local listener and returns the
/// number of connections it received.
// shortcut: sees proxy-aware clients only; raw sockets are covered by the dependency check.
fn connections_during_child(key: &str, value: &OsStr) -> usize {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    std::thread::spawn(move || {
        // Each accepted stream is dropped at once, so a client cannot hang.
        for _stream in listener.incoming().flatten() {
            seen.fetch_add(1, Ordering::SeqCst);
        }
    });
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "flow_child"])
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env(key, value);
    for var in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        cmd.env(var, &proxy).env(var.to_lowercase(), &proxy);
    }
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    // Let the accept thread drain the backlog.
    std::thread::sleep(std::time::Duration::from_millis(200));
    count.load(Ordering::SeqCst)
}

/// `(name, text)` of every file under `dir`, zip entries included.
fn artefacts(dir: &Path, found: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            artefacts(&path, found);
        } else if path.extension() == Some(OsStr::new("zip")) {
            let mut zip = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
            for i in 0..zip.len() {
                let mut file = zip.by_index(i).unwrap();
                let mut text = String::new();
                file.read_to_string(&mut text).unwrap();
                found.push((format!("zip!{}", file.name().unwrap()), text));
            }
        } else {
            let name = path.display().to_string();
            found.push((name, fs::read_to_string(&path).unwrap()));
        }
    }
}

/// Runs `tools/ci/pii-scan.ps1`; `None` when this machine has no `PowerShell`.
fn pii_scan(dir: &Path) -> Option<(Option<i32>, String)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/ci/pii-scan.ps1");
    for shell in ["pwsh", "powershell.exe"] {
        // Windows PowerShell started from WSL needs Windows paths.
        let native = |p: &Path| -> PathBuf {
            if cfg!(windows) || shell == "pwsh" {
                return p.to_owned();
            }
            let out = Command::new("wslpath").arg("-w").arg(p).output().unwrap();
            PathBuf::from(String::from_utf8(out.stdout).unwrap().trim())
        };
        match Command::new(shell).arg("-Help").output() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            other => other.unwrap(),
        };
        let out = Command::new(shell)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(native(&script))
            .arg("-Path")
            .arg(native(dir))
            .args(["-UserName", USER])
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        return Some((out.status.code(), log));
    }
    assert!(std::env::var_os("CI").is_none(), "CI must have PowerShell");
    eprintln!("no PowerShell: pii-scan.ps1 not run");
    None
}

// TC-INT-LOG-006: consent off -> 0 connections, and the PII grep over all artefacts is empty.
#[test]
fn tc_int_log_006_no_network_and_no_pii_with_consent_off() {
    let privacy = serde_json::to_value(Settings::default()).unwrap()["privacy"].clone();
    for consent in ["crash_reports", "telemetry"] {
        assert_ne!(privacy[consent], true, "{consent} must be off by default");
    }

    assert!(
        connections_during_child(CONTROL, OsStr::new("1")) > 0,
        "the proxy canary is blind"
    );
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        connections_during_child(FLOW_DIR, dir.path().as_os_str()),
        0
    );

    let mut found = Vec::new();
    artefacts(dir.path(), &mut found);
    assert!(!dir.path().join("outbox").exists());
    assert!(!found.iter().any(|(name, _)| name.contains("outbox")));
    for part in [
        "logs",
        "ledger.json",
        "-panic.json",
        "zip!manifest.json",
        "zip!logs/",
    ] {
        assert!(found.iter().any(|(n, _)| n.contains(part)), "no {part}");
    }
    for (name, text) in &found {
        assert!(!text.is_empty(), "{name}");
        for secret in SECRETS {
            assert!(!text.contains(secret), "{secret} in {name}: {text}");
        }
    }

    if let Some((code, log)) = pii_scan(dir.path()) {
        assert_eq!(code, Some(0), "{log}");
        // A planted leak must be caught, or the clean result above means nothing.
        fs::write(
            dir.path().join("leak.json"),
            r#"{"p":"C:\\Users\\x\\a.ARW","m":"lan@example.com","ip":"10.0.0.1"}"#,
        )
        .unwrap();
        let (code, log) = pii_scan(dir.path()).unwrap();
        assert_eq!(code, Some(1), "{log}");
        for rule in ["drive path", "email", "ipv4"] {
            assert!(log.contains(rule), "{rule} missed: {log}");
        }
    }
}

// REQ-F06-12: nothing that writes logs or crash reports can reach the network.
#[test]
fn tc_int_log_006_telemetry_and_webview_have_no_network_path() {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "--locked", "-p", "literaw-telemetry"])
        .args([
            "-e",
            "normal",
            "--prefix",
            "none",
            "--no-dedupe",
            "-f",
            "{p}|{f}",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8(out.stdout).unwrap();
    for line in tree.lines() {
        let (package, features) = line.split_once('|').unwrap();
        let krate = package.split(' ').next().unwrap_or_default();
        // T-D06-07 uses Sentry's envelope types with integrations and transport disabled.
        if matches!(
            (krate, features),
            ("sentry", "") | ("sentry-core", "client,rand") | ("sentry-types", "protocol")
        ) {
            continue;
        }
        for banned in [
            "reqwest",
            "hyper",
            "ureq",
            "curl",
            "sentry",
            "posthog",
            "opentelemetry",
        ] {
            assert!(!krate.starts_with(banned), "network client {krate}");
        }
    }

    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let csp = conf["app"]["security"]["csp"].as_str().unwrap();
    let connect = csp
        .split(';')
        .find_map(|d| d.trim().strip_prefix("connect-src "))
        .unwrap();
    assert_eq!(connect, "'self' ipc: http://ipc.localhost");
}
