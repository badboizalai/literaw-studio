//! HTTPS model fetcher: one allowed origin, system proxy, timeouts, Air-gapped (SPEC-M02).

use literaw_ai::download::{ByteStream, FetchError, ModelFetcher};
use reqwest::{
    StatusCode, Url,
    blocking::{Client, Response},
    header, redirect,
};
use std::io::{self, Read};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// `models.<var.domain>` (DEC-141), set at build time.
// shortcut: `config/<env>.toml` does not exist and the domain is not chosen (BLK-003); read the
// host from that file once it lands.
pub const MODELS_HOST: &str = match option_env!("LITERAW_MODELS_HOST") {
    Some(host) => host,
    None => "models.literaw.example",
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Applies to each read, not to the whole download.
const IO_TIMEOUT: Duration = Duration::from_secs(30);
const USER_AGENT: &str = concat!("LiteRAW/", env!("CARGO_PKG_VERSION"), " (Windows)");

#[derive(Debug)]
pub struct HttpModelFetcher {
    origin: Url,
    air_gapped: AtomicBool,
    /// Built on the download thread: a blocking client must not be created inside async code.
    client: OnceLock<Client>,
}

impl HttpModelFetcher {
    /// Only URLs on `origin` are fetched. It must be HTTPS; plain HTTP is accepted for a loopback
    /// address only (mock CDN).
    ///
    /// # Errors
    /// [`FetchError::HostNotAllowed`] for any other origin.
    pub fn new(origin: &str) -> Result<Self, FetchError> {
        let origin = Url::parse(origin).map_err(|_| FetchError::HostNotAllowed)?;
        let loopback = matches!(origin.host_str(), Some("127.0.0.1" | "[::1]"));
        if origin.scheme() != "https" && !(origin.scheme() == "http" && loopback) {
            return Err(FetchError::HostNotAllowed);
        }
        Ok(Self {
            origin,
            air_gapped: AtomicBool::new(false),
            client: OnceLock::new(),
        })
    }

    /// Setting `privacy.air_gapped`: while on, no connection is opened (REQ-M02-09).
    pub fn set_air_gapped(&self, on: bool) {
        self.air_gapped.store(on, Ordering::Relaxed);
    }

    fn client(&self) -> Result<&Client, FetchError> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        // No redirects: a redirect could leave the allowed host.
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(IO_TIMEOUT)
            .redirect(redirect::Policy::none())
            .build()
            .map_err(|_| FetchError::Io)?;
        Ok(self.client.get_or_init(|| client))
    }
}

impl ModelFetcher for HttpModelFetcher {
    fn get_range(
        &self,
        url: &str,
        from: u64,
        if_range: Option<&str>,
    ) -> Result<Box<dyn ByteStream>, FetchError> {
        if self.is_offline() {
            return Err(FetchError::Offline);
        }
        let url = Url::parse(url).map_err(|_| FetchError::HostNotAllowed)?;
        if url.origin() != self.origin.origin() {
            return Err(FetchError::HostNotAllowed);
        }
        let mut request = self.client()?.get(url);
        if from > 0 {
            request = request.header(header::RANGE, format!("bytes={from}-"));
            if let Some(etag) = if_range {
                request = request.header(header::IF_RANGE, etag);
            }
        }
        let response = request.send().map_err(|e| {
            if e.is_timeout() {
                FetchError::Timeout
            } else {
                FetchError::Io
            }
        })?;
        let text = |name| response.headers().get(name)?.to_str().ok();
        let etag = text(header::ETAG).map(str::to_owned);
        let (skip, total) = match response.status() {
            StatusCode::OK => {
                // The same object despite the Range header: drop the bytes we already have.
                let same = etag.as_deref() == if_range;
                (if same { from } else { 0 }, response.content_length())
            }
            StatusCode::PARTIAL_CONTENT => {
                let range = text(header::CONTENT_RANGE).unwrap_or_default();
                if !range.starts_with(&format!("bytes {from}-")) {
                    return Err(FetchError::Io);
                }
                (0, range.rsplit('/').next().and_then(|t| t.parse().ok()))
            }
            status => return Err(FetchError::Http(status.as_u16())),
        };
        Ok(Box::new(Body {
            response,
            skip,
            etag,
            total,
        }))
    }

    fn is_offline(&self) -> bool {
        self.air_gapped.load(Ordering::Relaxed)
    }
}

struct Body {
    response: Response,
    skip: u64,
    etag: Option<String>,
    total: Option<u64>,
}

impl ByteStream for Body {
    fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, FetchError> {
        let failed = |e: io::Error| {
            let timeout = e
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<reqwest::Error>())
                .is_some_and(reqwest::Error::is_timeout);
            if timeout {
                FetchError::Timeout
            } else {
                FetchError::Io
            }
        };
        if self.skip > 0 {
            let skipped = io::copy(&mut (&mut self.response).take(self.skip), &mut io::sink())
                .map_err(failed)?;
            if skipped != self.skip {
                return Err(FetchError::Io);
            }
            self.skip = 0;
        }
        let mut chunk = vec![0; 64 * 1024];
        let read = self.response.read(&mut chunk).map_err(failed)?;
        chunk.truncate(read);
        Ok((read > 0).then_some(chunk))
    }

    fn etag(&self) -> Option<&str> {
        self.etag.as_deref()
    }

    fn total_len(&self) -> Option<u64> {
        self.total
    }
}

/// Free bytes on the volume of `dir`, which must exist.
///
/// # Errors
/// The OS refused the query.
#[cfg(windows)]
pub fn free_space(dir: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0_u64;
    // SAFETY: `wide` is NUL-terminated and `free` outlives the call; the other outputs may be null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &raw mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(free)
}

/// Not checked outside Windows.
// shortcut: dev builds only; add a statvfs query if another OS ever ships.
///
/// # Errors
/// Never.
#[cfg(not(windows))]
pub fn free_space(_dir: &Path) -> io::Result<u64> {
    Ok(u64::MAX)
}
