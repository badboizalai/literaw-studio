//! `literaw://thumb/{imageId}/{256|1024}` and `literaw://preview/{imageId}/{edge}`.
//! URLs and responses never carry file paths (REQ-U02-26).

use tauri::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG};
use tauri::http::{HeaderName, HeaderValue, Response, StatusCode, Uri};

use crate::library::queue::{ThumbPriority, ThumbRequest};
use crate::library::thumb_source::ThumbOrigin;
use crate::library::thumbs::{ImageState, ThumbnailService, compute_etag};
use crate::library::{ImageKind, ThumbSize};

const MAX_PREVIEW_EDGE: u32 = 2560;

/// Answers one protocol request. Blocks on `SQLite` and, for previews, on the decoder.
#[must_use]
pub fn respond(service: &ThumbnailService, uri: &Uri) -> Response<Vec<u8>> {
    route(service, uri).unwrap_or_else(|| status(StatusCode::NOT_FOUND))
}

/// `None` = 404.
fn route(service: &ThumbnailService, uri: &Uri) -> Option<Response<Vec<u8>>> {
    // `literaw://thumb/id/256` has the route as host; `http://literaw.localhost/thumb/id/256`
    // (WebView2) has it as the first path segment.
    let mut parts = uri.path().split('/').filter(|p| !p.is_empty());
    let route = match uri.host() {
        Some(host @ ("thumb" | "preview")) => host,
        _ => parts.next()?,
    };
    let (id, size) = (parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let version = uri
        .query()
        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("v=")));
    match route {
        "thumb" => {
            let size = match size {
                "256" => ThumbSize::S256,
                "1024" => ThumbSize::S1024,
                _ => return None,
            };
            thumb(service, id, size, version)
        }
        "preview" => {
            let edge = size
                .parse()
                .ok()
                .filter(|e| (1..=MAX_PREVIEW_EDGE).contains(e))?;
            preview(service, id, edge, version)
        }
        _ => None,
    }
}

fn thumb(
    service: &ThumbnailService,
    id: &str,
    size: ThumbSize,
    version: Option<&str>,
) -> Option<Response<Vec<u8>>> {
    let image = service.image_state(id)?;
    match service.get_cached(id, size) {
        Ok(Some(cached)) => return Some(jpeg(cached.jpeg, &cached.etag, version)),
        Ok(None) => {}
        Err(err) => {
            tracing::warn!(image_id = %id, error = %err, "thumbnail cache read failed");
            return Some(status(StatusCode::INTERNAL_SERVER_ERROR));
        }
    }
    if let Some(code) = &image.error_code {
        return Some(placeholder(image.kind, Some(code)));
    }
    service.enqueue(ThumbRequest {
        image_id: id.to_owned(),
        folder_id: image.folder_id,
        size,
        priority: ThumbPriority::Visible,
        index: None,
    });
    Some(placeholder(image.kind, None))
}

fn preview(
    service: &ThumbnailService,
    id: &str,
    edge: u32,
    version: Option<&str>,
) -> Option<Response<Vec<u8>>> {
    let ImageState {
        kind,
        src_size,
        src_mtime,
        ..
    } = service.image_state(id)?;
    Some(match service.preview(id, edge)? {
        Ok(image) => {
            let etag = compute_etag(src_size, src_mtime, None, ThumbOrigin::Embedded);
            jpeg(image.jpeg, &etag, version)
        }
        Err(code) => placeholder(kind, Some(code.as_str())),
    })
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = code;
    response
}

fn with_header(
    mut response: Response<Vec<u8>>,
    name: HeaderName,
    value: &str,
) -> Response<Vec<u8>> {
    if let Ok(value) = HeaderValue::from_str(value) {
        response.headers_mut().insert(name, value);
    }
    response
}

/// Immutable only when the URL names this exact version, so a URL without `v=` (or with an old
/// one) is never pinned in the webview cache for a year.
fn jpeg(body: Vec<u8>, etag: &str, version: Option<&str>) -> Response<Vec<u8>> {
    let cache = if version == Some(etag) {
        "private, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let response = with_header(Response::new(body), CONTENT_TYPE, "image/jpeg");
    let response = with_header(response, CACHE_CONTROL, cache);
    with_header(response, ETAG, &format!("\"{etag}\""))
}

/// Placeholder tile (≤ 1 KB); the text is a file format name, not a translatable string.
fn placeholder(kind: ImageKind, error: Option<&str>) -> Response<Vec<u8>> {
    let format = match kind {
        ImageKind::Raw => "RAW",
        ImageKind::Jpeg => "JPEG",
        ImageKind::Tiff => "TIFF",
        ImageKind::Png => "PNG",
    };
    let color = if error.is_some() {
        "#c0605a"
    } else {
        "#8a8a8a"
    };
    let body = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 3 2\">\
         <rect width=\"3\" height=\"2\" fill=\"#2b2b2b\"/>\
         <text x=\"1.5\" y=\"1.15\" font-family=\"sans-serif\" font-size=\".4\" \
         text-anchor=\"middle\" fill=\"{color}\">{format}</text></svg>"
    );
    let response = with_header(
        Response::new(body.into_bytes()),
        CONTENT_TYPE,
        "image/svg+xml",
    );
    let response = with_header(response, CACHE_CONTROL, "no-store");
    match error {
        Some(code) => with_header(response, HeaderName::from_static("x-literaw-error"), code),
        None => response,
    }
}
