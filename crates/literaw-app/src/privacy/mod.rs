//! Local consent state and IPC commands for SPEC-D06.

pub mod commands;
pub mod consent;
pub mod crash;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::{SettingsChanged, emit_checked};
use crate::ipc::guard::{IpcResult, ipc_guard_with_request};
use crate::ipc::settings::map_store_error;
use crate::net::crash::CrashSender;
use commands::{ConsentOrigin, ConsentSaved, ConsentStatus};
use consent::{ConsentStore, PrivacyError};
use literaw_core::settings::{PrivacySettings, SettingsStore};
use reqwest::Url;
use serde::Serialize;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, Runtime};

/// Compile-time Sentry DSN; absent builds hide crash-reporting consent (REQ-D06-12).
pub const SENTRY_DSN: Option<&str> = option_env!("LITERAW_SENTRY_DSN");

const CONSENT_LOG_NAME: &str = "consent-log.jsonl";

/// Validates a Sentry DSN (`https://<key>@<host>[/prefix]/<project_id>`).
/// Plain `http://` is accepted only for loopback hosts (tests, REQ-D06-15).
#[must_use]
pub fn parse_sentry_dsn(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "[::1]"));
    if url.scheme() != "https" && !(url.scheme() == "http" && loopback) {
        return None;
    }
    if url.host_str().is_none_or(str::is_empty)
        || url.username().is_empty()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let project_id = url.path_segments()?.next_back()?;
    if project_id.is_empty() || !project_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(url)
}

/// Shared host state for privacy consent and destination availability (SPEC-D06).
pub struct PrivacyState {
    settings: Arc<SettingsStore>,
    consent: Arc<ConsentStore>,
    dsn: Option<Url>,
    sender: Option<CrashSender>,
    sending: Mutex<()>,
    write_lock: Mutex<()>,
}

impl PrivacyState {
    /// Opens privacy state backed by `settings` and the compile-time (or test) `dsn`.
    /// Malformed DSNs are treated as absent with a warning (REQ-D06-12).
    #[must_use]
    pub fn open(settings: Arc<SettingsStore>, dsn: Option<&str>) -> Self {
        let parsed = dsn.and_then(|raw| {
            if raw.trim().is_empty() {
                return None;
            }
            let parsed = parse_sentry_dsn(raw);
            if parsed.is_none() {
                tracing::warn!("invalid LITERAW_SENTRY_DSN; crash reporting unavailable");
            }
            parsed
        });
        let log = settings.path().with_file_name(CONSENT_LOG_NAME);
        let consent = ConsentStore::open(Arc::clone(&settings), log, parsed.is_some());
        Self {
            settings,
            consent: Arc::new(consent),
            sender: parsed
                .as_ref()
                .and_then(|url| CrashSender::new(url.as_str())),
            sending: Mutex::new(()),
            dsn: parsed,
            write_lock: Mutex::new(()),
        }
    }

    /// Current effective consent and destination availability for `priv_get_consent`.
    #[must_use]
    pub fn status(&self) -> ConsentStatus {
        let privacy = self.settings.get().privacy;
        ConsentStatus {
            telemetry: false,
            crash: self.consent.crash_allowed(),
            telemetry_available: false,
            crash_available: self.dsn.is_some(),
            air_gapped: privacy.air_gapped,
            needs_prompt: self.consent.needs_prompt(),
            consent_version: privacy.consent_version,
        }
    }

    /// Effective crash-reporting permission (switch + policy major + DSN + not Air-gapped).
    #[must_use]
    pub fn crash_allowed(&self) -> bool {
        self.consent.crash_allowed()
    }

    /// Parsed destination DSN, if configured and valid.
    #[must_use]
    pub fn dsn(&self) -> Option<&Url> {
        self.dsn.as_ref()
    }

    /// Persists a consent decision and emits `settings://changed` for modified `/privacy/*` paths.
    ///
    /// # Errors
    /// Returns `E_INVALID_ARG` for unavailable purposes, `E_PERMISSION` when settings are
    /// read-only or inaccessible, or `E_UNKNOWN` on other I/O failures.
    pub async fn set_consent<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        telemetry: bool,
        crash: bool,
        source: ConsentOrigin,
    ) -> IpcResult<ConsentSaved> {
        let req = ConsentRequest {
            telemetry,
            crash,
            source,
        };
        ipc_guard_with_request("priv_set_consent", &req, || async {
            let (result, paths) = {
                let _guard = self
                    .write_lock
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let before = self.settings.get().privacy;
                let result = self.consent.set(crash, telemetry, source.into());
                let after = self.settings.get().privacy;
                (result, changed_privacy_paths(&before, &after))
            };
            if !paths.is_empty()
                && let Err(err) = emit_checked(app, &SettingsChanged { paths })
            {
                tracing::warn!(error = %err, "failed to emit settings://changed");
            }
            let consent_version = result.map_err(|err| map_privacy_error(err, telemetry))?;
            Ok::<ConsentSaved, IpcError>(ConsentSaved { consent_version })
        })
        .await
    }
}

#[derive(Serialize)]
struct ConsentRequest {
    telemetry: bool,
    crash: bool,
    source: ConsentOrigin,
}

fn changed_privacy_paths(before: &PrivacySettings, after: &PrivacySettings) -> Vec<String> {
    let mut paths = Vec::new();
    if before.consent_at != after.consent_at {
        paths.push("/privacy/consent_at".to_owned());
    }
    if before.consent_version != after.consent_version {
        paths.push("/privacy/consent_version".to_owned());
    }
    if before.crash_reports != after.crash_reports {
        paths.push("/privacy/crash_reports".to_owned());
    }
    if before.telemetry != after.telemetry {
        paths.push("/privacy/telemetry".to_owned());
    }
    paths
}

fn map_privacy_error(err: PrivacyError, telemetry: bool) -> IpcError {
    match err {
        PrivacyError::Unavailable => IpcError::new(ErrorCode::InvalidArg).with_param(
            "path",
            if telemetry {
                "/privacy/telemetry"
            } else {
                "/privacy/crash_reports"
            },
        ),
        PrivacyError::ReadOnly => IpcError::new(ErrorCode::Permission),
        PrivacyError::Io(io_err) => IpcError::new(match io_err.kind() {
            io::ErrorKind::PermissionDenied => ErrorCode::Permission,
            _ => ErrorCode::Unknown,
        }),
        PrivacyError::Json(_) => IpcError::new(ErrorCode::Unknown),
        PrivacyError::Settings(store_err) => map_store_error(store_err),
    }
}
