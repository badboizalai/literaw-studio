//! Custom `literaw://` protocol (SPEC-U02, contracts/thumb-protocol.md). On Windows WebView2
//! the same URLs arrive as `http://literaw.localhost/…`.

use std::sync::Arc;

use tauri::http::{Request, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::library::thumbs::ThumbnailService;

pub mod thumb;

/// Asynchronous handler: `SQLite` and decoding run on the blocking pool, never the main thread.
#[allow(clippy::needless_pass_by_value)] // signature required by Tauri
pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let service = ctx
        .app_handle()
        .try_state::<Arc<ThumbnailService>>()
        .map(|state| Arc::clone(state.inner()));
    tauri::async_runtime::spawn_blocking(move || {
        responder.respond(if let Some(service) = service {
            thumb::respond(&service, request.uri())
        } else {
            let mut response = Response::new(Vec::new());
            *response.status_mut() = StatusCode::NOT_FOUND;
            response
        });
    });
}
