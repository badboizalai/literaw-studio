//! Custom `literaw://` protocol (SPEC-U02, contracts/thumb-protocol.md; `preset-thumb`: SPEC-L01,
//! contracts/ipc-preset.md §2; `mask`: SPEC-M01). On Windows WebView2 the same URLs arrive as `http://literaw.localhost/…`.

use std::sync::Arc;

use literaw_preset::PresetLibrary;
use tauri::http::{Request, Response, StatusCode, Uri};
use tauri::{AppHandle, Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::ipc::version::SessionRegistry;
use crate::library::thumbs::ThumbnailService;
use crate::preset::thumb::PresetThumbs;

pub mod thumb;

/// Asynchronous handler: `SQLite` and decoding run on the blocking pool, never the main thread.
#[allow(clippy::needless_pass_by_value)] // signature required by Tauri
pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        responder.respond(answer(&app, request.uri()).unwrap_or_else(|| {
            let mut response = Response::new(Vec::new());
            *response.status_mut() = StatusCode::NOT_FOUND;
            response
        }));
    });
}

/// `None` if the service behind the route is not running.
fn answer<R: Runtime>(app: &AppHandle<R>, uri: &Uri) -> Option<Response<Vec<u8>>> {
    if uri.host() == Some("preset-thumb") || uri.path().starts_with("/preset-thumb/") {
        let thumbs = app.try_state::<PresetThumbs>()?;
        let sessions = app.try_state::<SessionRegistry>()?;
        let library = app.try_state::<Arc<PresetLibrary>>()?;
        return Some(crate::preset::thumb::respond(
            &thumbs, &sessions, &library, uri,
        ));
    }
    if uri.host() == Some("mask") || uri.path().starts_with("/mask/") {
        let sessions = app.try_state::<SessionRegistry>()?;
        return Some(crate::ipc::mask_overlay::respond(&sessions, uri));
    }
    let service = app.try_state::<Arc<ThumbnailService>>()?;
    Some(thumb::respond(&service, uri))
}
