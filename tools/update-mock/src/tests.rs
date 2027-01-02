#![allow(clippy::unwrap_used)]

use std::time::Duration;

use hyper::body::Bytes;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

use crate::fixtures::{Asset, Fixtures};
use crate::scenario::Scenario;
use crate::server::{App, serve};

const CHECK: &str = "/v1/stable/windows-x86_64/1.0.0";
const INSTALLER: &str = "/installer.exe";
const PAYLOAD: &[u8] = b"0123456789";

fn scenario(id: &str) -> Scenario {
    id.parse().unwrap()
}

struct Server {
    port: u16,
    log: std::path::PathBuf,
    task: tokio::task::JoinHandle<anyhow::Result<()>>,
    _temp: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Server {
    async fn new(initial: Scenario) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let log = temp.path().join("requests.jsonl");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let asset = |body: &'static [u8], signature: &str| Asset {
            body: Bytes::from_static(body),
            signature: signature.repeat(100),
        };
        let fixtures = Fixtures {
            valid: asset(PAYLOAD, "v"),
            bad_signature: "b".repeat(100),
            next_signature: "n".repeat(100),
            unknown_signature: "u".repeat(100),
            unsigned: asset(b"unsigned", "a"),
            fails: Some(asset(b"exit 1", "f")),
        };
        let app = App::new(port, initial, fixtures, &log, 40).unwrap();
        let task = tokio::spawn(serve(listener, app));
        Self {
            port,
            log,
            task,
            _temp: temp,
        }
    }

    async fn request(&self, method: &str, path: &str, headers: &str, body: &str) -> Reply {
        timeout(Duration::from_secs(3), async {
            let mut stream = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
            let request = format!(
                "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).await.unwrap();
            let end = bytes.windows(4).position(|v| v == b"\r\n\r\n").unwrap();
            Reply {
                head: String::from_utf8(bytes[..end].to_vec()).unwrap().to_ascii_lowercase(),
                body: bytes[end + 4..].to_vec(),
            }
        })
        .await
        .unwrap()
    }

    async fn select(&self, selected: Scenario) -> Value {
        let reply = self
            .request(
                "POST",
                "/__admin/scenario",
                "",
                &json!({"id": selected.id()}).to_string(),
            )
            .await;
        assert_eq!(reply.status(), 200);
        reply.json()
    }

    async fn get(&self, path: &str, headers: &str) -> Reply {
        self.request("GET", path, headers, "").await
    }
}

struct Reply {
    head: String,
    body: Vec<u8>,
}

impl Reply {
    fn status(&self) -> u16 {
        self.head
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

#[tokio::test]
async fn single_byte_ranges_include_bounds_and_reject_unsatisfiable_requests() {
    // TC-INT-UPD-003 (HTTP Range served by mock)
    let server = Server::new(scenario("valid")).await;
    for (range, content_range, expected) in [
        ("bytes=4-", "bytes 4-9/10", &PAYLOAD[4..]),
        ("bytes=2-4", "bytes 2-4/10", &PAYLOAD[2..5]),
        ("bytes=-3", "bytes 7-9/10", &PAYLOAD[7..]),
        ("bytes=7-100", "bytes 7-9/10", &PAYLOAD[7..]),
        ("bytes=-20", "bytes 0-9/10", PAYLOAD),
    ] {
        let reply = server.get(INSTALLER, &format!("Range: {range}\r\n")).await;
        assert_eq!(reply.status(), 206);
        assert!(
            reply
                .head
                .contains(&format!("content-range: {content_range}"))
        );
        assert!(reply.head.contains("accept-ranges: bytes"));
        assert_eq!(reply.body, expected);
    }
    for range in [
        "bytes=10-",
        "bytes=5-2",
        "bytes=-0",
        "bytes=0-2,4-6",
        "items=0-1",
        "bytes=+0-1",
    ] {
        let reply = server.get(INSTALLER, &format!("Range: {range}\r\n")).await;
        assert_eq!(reply.status(), 416);
        assert!(reply.head.contains("content-range: bytes */10"));
    }
}

#[tokio::test]
async fn cuts_the_real_tcp_stream_at_forty_percent_and_resumes() {
    // TC-INT-UPD-003 (transport fault and resume served by mock)
    let server = Server::new(scenario("cut-40")).await;
    assert_eq!(
        server.get(INSTALLER, "Range: bytes=10-\r\n").await.status(),
        416
    );
    let first = server.get(INSTALLER, "").await;
    assert_eq!(first.status(), 200);
    assert!(first.head.contains("content-length: 10"));
    assert_eq!(first.body, PAYLOAD[..4]);
    let rest = server.get(INSTALLER, "Range: bytes=4-\r\n").await;
    assert_eq!(rest.status(), 206);
    assert_eq!([first.body, rest.body].concat(), PAYLOAD);
    assert_eq!(server.get(INSTALLER, "").await.body, PAYLOAD);
    server.select(scenario("cut-always")).await;
    for (start, expected, length) in [
        (0, &PAYLOAD[..4], 10),
        (4, &PAYLOAD[4..6], 6),
        (6, &PAYLOAD[6..7], 4),
        (9, &PAYLOAD[9..9], 1),
    ] {
        let reply = server
            .get(INSTALLER, &format!("Range: bytes={start}-\r\n"))
            .await;
        assert_eq!(reply.status(), 206);
        assert!(reply.head.contains(&format!("content-length: {length}")));
        assert_eq!(reply.body, expected);
    }
    server.select(scenario("cut-40")).await;
    assert_eq!(server.get(INSTALLER, "").await.body, PAYLOAD[..4]);
}

#[tokio::test]
async fn manifest_and_download_faults_match_the_scenarios() {
    let server = Server::new(scenario("valid")).await;
    // TC-INT-UPD-001 / TC-E2E-UPD-001 (mock responses)
    let baseline = server.get(CHECK, "").await.json();
    assert_eq!(baseline["version"], "1.0.3");
    assert_eq!(
        baseline["platforms"]["windows-x86_64"]["url"],
        format!("http://127.0.0.1:{}{INSTALLER}", server.port)
    );
    assert_eq!(
        baseline["platforms"]["windows-x86_64"]["size"],
        PAYLOAD.len()
    );
    server.select(scenario("none")).await;
    assert_eq!(server.get(CHECK, "").await.status(), 204);

    // TC-INT-UPD-002 (mock responses)
    for (selected, sig, expected) in [
        (scenario("bad-signature"), "b", PAYLOAD),
        (scenario("tampered-body"), "v", b"1123456789".as_slice()),
        (scenario("unknown-key"), "u", PAYLOAD),
        (scenario("next-key"), "n", PAYLOAD),
        (scenario("no-authenticode"), "a", b"unsigned".as_slice()),
    ] {
        server.select(selected).await;
        let manifest = server.get(CHECK, "").await.json();
        assert_eq!(
            manifest["platforms"]["windows-x86_64"]["signature"],
            sig.repeat(100)
        );
        assert_eq!(server.get(INSTALLER, "").await.body, expected);
    }
    server.select(scenario("foreign-url")).await;
    assert_eq!(
        server.get(CHECK, "").await.json()["platforms"]["windows-x86_64"]["url"],
        "https://foreign.invalid/installer.exe"
    );
    server.select(scenario("bad-schema")).await;
    let bad = server.get(CHECK, "").await.json();
    assert_eq!(bad["version"], "invalid");
    assert!(
        bad["platforms"]["windows-x86_64"]
            .get("signature")
            .is_none()
    );
    server.select(scenario("oversize")).await;
    assert_eq!(
        server.get(CHECK, "").await.json()["platforms"]["windows-x86_64"]["size"],
        167_772_160
    );
}

#[tokio::test]
async fn policy_scenarios_and_admin_switch_are_observable() {
    let server = Server::new(scenario("downgrade")).await;
    // TC-INT-UPD-005 (mock manifests)
    assert_eq!(server.get(CHECK, "").await.json()["version"], "0.0.1");
    server.select(scenario("major-2")).await;
    assert_eq!(server.get(CHECK, "").await.json()["version"], "2.0.0");

    // TC-INT-UPD-006 (mock routing and bucket boundary)
    server.select(scenario("channel-split")).await;
    assert_eq!(server.get(CHECK, "").await.json()["version"], "1.0.3");
    assert_eq!(
        server.get("/v1/beta/windows-x86_64/1.0.0", "").await.json()["version"],
        "1.1.0-beta.2"
    );
    server.select(scenario("rollout-10")).await;
    assert_eq!(
        server.get(CHECK, "X-Install-Bucket: 9\r\n").await.status(),
        200
    );
    for header in ["", "X-Install-Bucket: 10\r\n", "X-Install-Bucket: -1\r\n"] {
        assert_eq!(server.get(CHECK, header).await.status(), 204);
    }

    // TC-INT-UPD-007 (observable requests even without a manifest)
    server.select(scenario("record-only")).await;
    assert_eq!(
        server
            .get(
                CHECK,
                "X-Install-Bucket: 17\r\nX-Test: first\r\nX-Test: second\r\n"
            )
            .await
            .status(),
        204
    );
    let log = std::fs::read_to_string(&server.log).unwrap();
    let last: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert!(last["ts"].is_number());
    assert_eq!(last["method"], "GET");
    assert_eq!(last["path"], CHECK);
    assert_eq!(last["headers"]["x-install-bucket"], json!(["17"]));
    assert_eq!(last["headers"]["x-test"], json!(["first", "second"]));

    // TC-INT-UPD-012 (mock response for portable client)
    server.select(scenario("portable")).await;
    assert_eq!(server.get(CHECK, "").await.status(), 200);

    // TC-INT-UPD-013 (mock rollout goes from 100 to 0)
    server.select(scenario("kill-switch")).await;
    assert_eq!(server.get(CHECK, "").await.status(), 200);
    server.select(scenario("kill-switch")).await;
    assert_eq!(
        server.get(CHECK, "X-Install-Bucket: 0\r\n").await.status(),
        204
    );
    assert_eq!(
        server
            .request("POST", "/__admin/scenario", "", r#"{"id":"invalid"}"#)
            .await
            .status(),
        400
    );
    assert_eq!(server.get(CHECK, "").await.status(), 204);
}

#[tokio::test]
async fn network_and_installer_scenarios_expose_the_expected_faults() {
    // TC-INT-UPD-004 (mock HTTP error, delay and reserved DNS hostname)
    let mut server = Server::new(scenario("http-500")).await;
    assert_eq!(server.get(CHECK, "").await.status(), 500);
    let selected = scenario("timeout-15s");
    assert_eq!(selected.delay(false), Duration::from_secs(15));
    server.select(selected).await;
    assert!(
        timeout(Duration::from_millis(100), server.get(CHECK, ""))
            .await
            .is_err()
    );
    let dns = server.select(scenario("dns-fail")).await;
    assert_eq!(
        dns["endpoint"],
        format!("http://update-mock.invalid:{}", server.port)
    );

    // TC-INT-UPD-011 (mock delays only the installer)
    let selected = scenario("valid-slow");
    assert_eq!(selected.delay(true), Duration::from_mins(1));
    server.select(selected).await;
    assert_eq!(server.get(CHECK, "").await.status(), 200);
    assert!(
        timeout(Duration::from_millis(100), server.get(INSTALLER, ""))
            .await
            .is_err()
    );

    // TC-E2E-UPD-002 (mock selects the job's failure installer)
    server.select(scenario("installer-fails")).await;
    assert_eq!(
        server.get(CHECK, "").await.json()["platforms"]["windows-x86_64"]["signature"],
        "f".repeat(100)
    );
    assert_eq!(server.get(INSTALLER, "").await.body, b"exit 1");

    // TC-E2E-UPD-003 (mock goes offline)
    server.select(scenario("rollback-offline")).await;
    timeout(Duration::from_secs(3), &mut server.task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(
        TcpStream::connect(("127.0.0.1", server.port))
            .await
            .is_err()
    );
}

#[test]
#[ignore = "requires minisign on PATH"]
fn runtime_keys_and_signature_faults_verify_with_minisign() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::{fs, process::Command};

    let work = tempfile::tempdir().unwrap();
    let keys = work.path().join("keys");
    fs::create_dir(&keys).unwrap();
    let public = keys.join("current.pub");
    let secret = keys.join("current.key");
    assert!(
        Command::new("minisign")
            .args(["-G", "-W", "-p"])
            .arg(&public)
            .arg("-s")
            .arg(&secret)
            .output()
            .unwrap()
            .status
            .success()
    );
    let original_pub = fs::read(&public).unwrap();
    let fixtures = Fixtures::load(None, &keys).unwrap();
    assert_eq!(fs::read(public).unwrap(), original_pub);
    assert_eq!(
        STANDARD
            .decode(fs::read(keys.join("current.pub.b64")).unwrap())
            .unwrap(),
        original_pub
    );
    assert!(!keys.join("next.key").exists());
    assert!(!keys.join("unknown.key").exists());

    let payload = work.path().join("payload");
    let signature = work.path().join("payload.minisig");
    let verify = |bytes: &[u8], encoded: &str, key: &str| {
        fs::write(&payload, bytes).unwrap();
        fs::write(&signature, STANDARD.decode(encoded).unwrap()).unwrap();
        Command::new("minisign")
            .args(["-V", "-p"])
            .arg(keys.join(format!("{key}.pub")))
            .arg("-m")
            .arg(&payload)
            .arg("-x")
            .arg(&signature)
            .output()
            .unwrap()
            .status
            .success()
    };
    let bytes = &fixtures.valid.body;
    assert!(verify(bytes, &fixtures.valid.signature, "current"));
    assert!(verify(
        &fixtures.unsigned.body,
        &fixtures.unsigned.signature,
        "current"
    ));
    assert!(!verify(bytes, &fixtures.bad_signature, "current"));
    let mut tampered = bytes.to_vec();
    tampered[0] ^= 1;
    assert!(!verify(&tampered, &fixtures.valid.signature, "current"));
    assert!(verify(bytes, &fixtures.next_signature, "next"));
    assert!(!verify(bytes, &fixtures.unknown_signature, "current"));
    assert!(verify(bytes, &fixtures.unknown_signature, "unknown"));
}
