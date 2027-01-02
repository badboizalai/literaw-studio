//! Sends crash envelopes to the host of the Sentry DSN and nowhere else (SPEC-D06 REQ-D06-05,
//! -14, -15).

use crate::privacy::parse_sentry_dsn;
use reqwest::{Body, Client, StatusCode, Url, header, redirect};
use serde::Serialize;
use specta::Type;
use std::io;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// One whole attempt: 5 MB at about 0.35 Mbit/s.
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(120);
/// Waits before the first, second and third attempt.
const DELAYS: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(2),
];
const CHUNK: usize = 16 * 1024;
/// How often consent is checked while waiting for the network.
const CONSENT_POLL: Duration = Duration::from_millis(50);
const CLIENT_NAME: &str = concat!("LiteRAW/", env!("CARGO_PKG_VERSION"));

/// Asked before every attempt and every body chunk.
pub type Allowed = Arc<dyn Fn() -> bool + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FailReason {
    TooLarge,
    PiiBlocked,
    Network,
}

enum Attempt {
    Sent,
    Retry,
    GiveUp,
}

pub struct CrashSender {
    endpoint: Url,
    auth: String,
    /// Built on the first send, so nothing exists while reporting is off (REQ-D06-02).
    client: OnceLock<Client>,
}

impl CrashSender {
    /// `None` unless `dsn` passes [`parse_sentry_dsn`] (HTTPS, or HTTP to loopback for tests).
    #[must_use]
    pub fn new(dsn: &str) -> Option<Self> {
        let mut endpoint = parse_sentry_dsn(dsn)?;
        let auth = format!(
            "Sentry sentry_version=7, sentry_client={CLIENT_NAME}, sentry_key={}",
            endpoint.username()
        );
        let project = endpoint.path_segments()?.next_back()?.to_owned();
        endpoint.set_username("").ok()?;
        endpoint.set_password(None).ok()?;
        endpoint
            .path_segments_mut()
            .ok()?
            .pop()
            .extend(["api", project.as_str(), "envelope", ""]);
        Some(Self {
            endpoint,
            auth,
            client: OnceLock::new(),
        })
    }

    /// Posts a gzipped envelope, at most three times. Blocks: call it from a blocking thread.
    ///
    /// # Errors
    /// [`FailReason::Network`] when every attempt failed, the server refused the envelope or
    /// `allowed` turned false.
    pub fn send(&self, body: Vec<u8>, allowed: &Allowed) -> Result<(), FailReason> {
        let body = Arc::new(body);
        for delay in DELAYS {
            let start = Instant::now();
            while allowed() && start.elapsed() < delay {
                thread::sleep(CONSENT_POLL);
            }
            if !allowed() {
                break;
            }
            match self.attempt(&body, allowed) {
                Attempt::Sent => return Ok(()),
                Attempt::Retry => {}
                Attempt::GiveUp => break,
            }
        }
        Err(FailReason::Network)
    }

    /// The request runs as a task, so it can be dropped (which closes the connection) even while
    /// the peer reads nothing.
    fn attempt(&self, body: &Arc<Vec<u8>>, allowed: &Allowed) -> Attempt {
        let Some(client) = self.client() else {
            return Attempt::GiveUp;
        };
        let (bytes, may_send) = (Arc::clone(body), Arc::clone(allowed));
        let chunks = (0..bytes.len()).step_by(CHUNK).map(move |from| {
            if may_send() {
                Ok(bytes[from..bytes.len().min(from + CHUNK)].to_vec())
            } else {
                Err(io::Error::from(io::ErrorKind::ConnectionAborted))
            }
        });
        let request = client
            .post(self.endpoint.clone())
            .header("X-Sentry-Auth", &self.auth)
            .header(header::CONTENT_TYPE, "application/x-sentry-envelope")
            .header(header::CONTENT_ENCODING, "gzip")
            .header(header::CONTENT_LENGTH, body.len())
            .body(Body::wrap_stream(futures_util::stream::iter(chunks)));
        let (done, result) = channel();
        let task = tauri::async_runtime::spawn(async move {
            let _ = done.send(request.send().await.map(|response| response.status()));
        });
        loop {
            match result.recv_timeout(CONSENT_POLL) {
                Ok(Ok(status)) if status.is_success() => return Attempt::Sent,
                Ok(Ok(status)) => {
                    tracing::warn!(status = status.as_u16(), "crash report refused");
                    let retry = status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
                    return if retry {
                        Attempt::Retry
                    } else {
                        Attempt::GiveUp
                    };
                }
                Ok(Err(error)) => {
                    tracing::warn!(error = %error.without_url(), "crash report not sent");
                    return Attempt::Retry;
                }
                Err(RecvTimeoutError::Timeout) if allowed() => {}
                Err(_) => {
                    task.abort();
                    return Attempt::GiveUp;
                }
            }
        }
    }

    fn client(&self) -> Option<&Client> {
        if let Some(client) = self.client.get() {
            return Some(client);
        }
        // No redirects: a redirect could leave the DSN host.
        let client = Client::builder()
            .user_agent(CLIENT_NAME)
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(ATTEMPT_TIMEOUT)
            .redirect(redirect::Policy::none())
            .build()
            .inspect_err(|err| tracing::warn!(error = %err, "no HTTP client for crash reports"))
            .ok()?;
        Some(self.client.get_or_init(|| client))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // TC-INT-TEL-004: the key travels in the auth header only, and plain HTTP is refused.
    #[test]
    fn endpoint_keeps_the_dsn_host_and_prefix_without_credentials() {
        let sender = CrashSender::new("https://key:secret@sentry.example/prefix/42").unwrap();
        assert_eq!(
            sender.endpoint.as_str(),
            "https://sentry.example/prefix/api/42/envelope/"
        );
        assert!(sender.auth.ends_with("sentry_key=key"));
        assert!(sender.client.get().is_none());
        assert!(CrashSender::new("http://key@sentry.example/42").is_none());
    }
}
