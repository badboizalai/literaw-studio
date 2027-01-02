use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio::time::sleep;

use crate::download::{CutTransport, HttpBody, download};
use crate::fixtures::Fixtures;
use crate::scenario::Scenario;

const ADMIN: &str = "/__admin/scenario";
pub(crate) const INSTALLER: &str = "/installer.exe";
pub(crate) const DEFAULT_VERSION: &str = "1.0.3";

struct Selection {
    scenario: Scenario,
    cut_once: bool,
    rollout_disabled: bool,
}

pub(crate) struct App {
    port: u16,
    version: String,
    selection: Mutex<Selection>,
    fixtures: Fixtures,
    log: Mutex<File>,
    cut_percent: usize,
}

impl App {
    pub(crate) fn new(
        port: u16,
        initial: Scenario,
        fixtures: Fixtures,
        log: &Path,
        cut_percent: usize,
    ) -> Result<Self> {
        ensure!(
            initial != Scenario::InstallerFails || fixtures.fails.is_some(),
            "installer-fails needs installer-fails.exe in --fixtures"
        );
        Ok(Self {
            port,
            version: DEFAULT_VERSION.into(),
            selection: Mutex::new(Selection {
                scenario: initial,
                cut_once: false,
                rollout_disabled: false,
            }),
            fixtures,
            log: Mutex::new(
                File::create(log).with_context(|| format!("open log {}", log.display()))?,
            ),
            cut_percent,
        })
    }

    pub(crate) fn with_version(mut self, version: String) -> Self {
        self.version = version;
        self
    }

    pub(crate) fn endpoint(&self, scenario: Scenario) -> String {
        let host = if scenario == Scenario::DnsFail {
            "update-mock.invalid"
        } else {
            "127.0.0.1"
        };
        format!("http://{host}:{}", self.port)
    }

    fn log(&self, request: &Request<Incoming>) -> Result<()> {
        let mut headers = BTreeMap::<_, Vec<_>>::new();
        for (name, value) in request.headers() {
            headers
                .entry(name.as_str())
                .or_default()
                .push(String::from_utf8_lossy(value.as_bytes()));
        }
        let line = json!({
            "ts": SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
            "method": request.method().as_str(),
            "path": request.uri().path(),
            "headers": headers,
        });
        let mut log = self
            .log
            .lock()
            .map_err(|_| anyhow::anyhow!("request log lock poisoned"))?;
        writeln!(log, "{line}")?;
        Ok(())
    }

    async fn handle(
        &self,
        request: Request<Incoming>,
        cut: Arc<AtomicBool>,
        stop: &AtomicBool,
    ) -> Result<Response<HttpBody>> {
        self.log(&request)?;
        let path = request.uri().path();
        if request.method() == Method::POST && path == ADMIN {
            return self.select(request.into_body(), stop).await;
        }
        if request.method() != Method::GET {
            return empty(StatusCode::METHOD_NOT_ALLOWED);
        }

        if path == INSTALLER {
            let (response, delay) = {
                let mut active = self
                    .selection
                    .lock()
                    .map_err(|_| anyhow::anyhow!("scenario lock poisoned"))?;
                let scenario = active.scenario;
                let first_cut = scenario == Scenario::Cut40 && !active.cut_once;
                let should_cut = first_cut || scenario == Scenario::CutAlways;
                let (bytes, _) = self.asset(scenario)?;
                let bytes = if scenario == Scenario::TamperedBody {
                    let mut changed = bytes.to_vec();
                    changed[0] ^= 1;
                    Bytes::from(changed)
                } else {
                    bytes.clone()
                };
                let response = download(
                    &bytes,
                    request.headers(),
                    should_cut.then_some(self.cut_percent),
                    cut,
                )?;
                if first_cut && response.status().is_success() {
                    active.cut_once = true;
                }
                (response, scenario.delay(true))
            };
            if !delay.is_zero() {
                sleep(delay).await;
            }
            return Ok(response);
        }

        let Some((channel, current)) = update_route(path) else {
            return empty(StatusCode::NOT_FOUND);
        };
        let (scenario, rollout_disabled) = {
            let active = self
                .selection
                .lock()
                .map_err(|_| anyhow::anyhow!("scenario lock poisoned"))?;
            (active.scenario, active.rollout_disabled)
        };
        let delay = scenario.delay(false);
        if !delay.is_zero() {
            sleep(delay).await;
        }
        match scenario {
            Scenario::None | Scenario::RecordOnly => empty(StatusCode::NO_CONTENT),
            Scenario::Http500 | Scenario::Timeout15s => empty(StatusCode::INTERNAL_SERVER_ERROR),
            Scenario::DnsFail => empty(StatusCode::SERVICE_UNAVAILABLE),
            Scenario::KillSwitch | Scenario::Rollout10 => {
                let bucket = request
                    .headers()
                    .get("x-install-bucket")
                    .and_then(|v| v.to_str().ok())
                    .filter(|v| v.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|v| v.parse::<u8>().ok())
                    .filter(|v| *v < 100)
                    .unwrap_or(99);
                let limit = match scenario {
                    Scenario::Rollout10 => 10,
                    _ if rollout_disabled => 0,
                    _ => 100,
                };
                let newer = semver::Version::parse(current)
                    .ok()
                    .zip(semver::Version::parse(&self.version).ok())
                    .is_some_and(|(current, offered)| offered > current);
                if bucket >= limit || !newer {
                    return empty(StatusCode::NO_CONTENT);
                }
                json_response(&self.manifest(channel, scenario)?)
            }
            _ => json_response(&self.manifest(channel, scenario)?),
        }
    }

    async fn select(&self, body: Incoming, stop: &AtomicBool) -> Result<Response<HttpBody>> {
        #[derive(Deserialize)]
        struct Change {
            id: String,
        }

        let Ok(body) = Limited::new(body, 1024).collect().await else {
            return empty(StatusCode::PAYLOAD_TOO_LARGE);
        };
        let Ok(change) = serde_json::from_slice::<Change>(&body.to_bytes()) else {
            return empty(StatusCode::BAD_REQUEST);
        };
        let Ok(scenario) = change.id.parse::<Scenario>() else {
            return empty(StatusCode::BAD_REQUEST);
        };
        if scenario == Scenario::InstallerFails && self.fixtures.fails.is_none() {
            return empty(StatusCode::CONFLICT);
        }
        let mut active = self
            .selection
            .lock()
            .map_err(|_| anyhow::anyhow!("scenario lock poisoned"))?;
        *active = Selection {
            scenario,
            cut_once: false,
            rollout_disabled: scenario == Scenario::KillSwitch && active.scenario == scenario,
        };
        if scenario == Scenario::RollbackOffline {
            stop.store(true, Ordering::Relaxed);
        }
        json_response(&json!({"id": scenario.id(), "endpoint": self.endpoint(scenario)}))
    }

    fn asset(&self, scenario: Scenario) -> Result<(&Bytes, &str)> {
        let signed = &self.fixtures.valid;
        Ok(match scenario {
            Scenario::BadSignature => (&signed.body, &self.fixtures.bad_signature),
            Scenario::NextKey => (&signed.body, &self.fixtures.next_signature),
            Scenario::UnknownKey => (&signed.body, &self.fixtures.unknown_signature),
            Scenario::NoAuthenticode => (
                &self.fixtures.unsigned.body,
                &self.fixtures.unsigned.signature,
            ),
            Scenario::InstallerFails => {
                let asset = self
                    .fixtures
                    .fails
                    .as_ref()
                    .context("missing installer-fails.exe")?;
                (&asset.body, &asset.signature)
            }
            _ => (&signed.body, &signed.signature),
        })
    }

    fn manifest(&self, channel: &str, scenario: Scenario) -> Result<Value> {
        let version = match scenario {
            Scenario::BadSchema => "invalid",
            Scenario::Downgrade => "0.0.1",
            Scenario::Major2 => "2.0.0",
            Scenario::ChannelSplit if channel == "beta" => "1.1.0-beta.2",
            Scenario::ChannelSplit => "1.0.3",
            _ => &self.version,
        };
        let url = if scenario == Scenario::ForeignUrl {
            format!("https://foreign.invalid{INSTALLER}")
        } else {
            format!("{}{INSTALLER}", self.endpoint(scenario))
        };
        let (bytes, signature) = self.asset(scenario)?;
        let size = if scenario == Scenario::Oversize {
            167_772_160
        } else {
            bytes.len()
        };
        let mut platform = json!({ "url": url, "size": size });
        if scenario != Scenario::BadSchema {
            platform["signature"] = json!(signature);
        }
        Ok(json!({
            "version": version,
            "notes": "Bản cập nhật thử nghiệm.",
            "notes_en": "Test update.",
            "pub_date": "2026-01-01T00:00:00Z",
            "platforms": { "windows-x86_64": platform }
        }))
    }
}

fn update_route(path: &str) -> Option<(&str, &str)> {
    let (channel, rest) = path.strip_prefix("/v1/")?.split_once('/')?;
    let version = rest.strip_prefix("windows-x86_64/")?;
    (matches!(channel, "stable" | "beta") && !version.is_empty() && !version.contains('/'))
        .then_some((channel, version))
}

fn empty(status: StatusCode) -> Result<Response<HttpBody>> {
    Ok(Response::builder()
        .status(status)
        .body(Full::default().boxed())?)
}

fn json_response(body: &Value) -> Result<Response<HttpBody>> {
    Ok(Response::builder()
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(serde_json::to_vec(body)?)).boxed())?)
}

pub(crate) async fn serve(listener: TcpListener, app: App) -> Result<()> {
    let app = Arc::new(app);
    let shutdown = Arc::new(Notify::new());
    loop {
        tokio::select! {
            biased;
            () = shutdown.notified() => return Ok(()),
            accepted = listener.accept() => {
                let (socket, _) = accepted?;
                let app = Arc::clone(&app);
                let shutdown = Arc::clone(&shutdown);
                tokio::spawn(async move {
                    let cut = Arc::new(AtomicBool::new(false));
                    let stop = AtomicBool::new(false);
                    let transport = CutTransport { io: TokioIo::new(socket), cut: Arc::clone(&cut) };
                    let service = service_fn(|request| async {
                        let response = app.handle(request, Arc::clone(&cut), &stop).await
                            .unwrap_or_else(|error| {
                                eprintln!("{error:#}");
                                let mut response = Response::new(Full::default().boxed());
                                *response.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
                                response
                            });
                        Ok::<_, Infallible>(response)
                    });
                    let _ = http1::Builder::new().keep_alive(false)
                        .serve_connection(transport, service).await;
                    if stop.load(Ordering::Relaxed) {
                        shutdown.notify_one();
                    }
                });
            }
        }
    }
}
