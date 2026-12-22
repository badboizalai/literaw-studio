//! Closing an image: release the session and flush its sidecar (SPEC-P13 REQ-P13-12; T-P13-08).

use std::time::Duration;

use literaw_io::sidecar::SidecarWriter;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::version::SessionRegistry;

/// Flush budget per image (REQ-P13-12).
pub(super) const FLUSH_TIMEOUT: Duration = Duration::from_millis(200);

/// Removes the session, so no more changes are accepted, then writes what it has not saved.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_SIDECAR_WRITE` if the flush fails. The session is
/// closed even then, and `writer` keeps the bytes and retries (REQ-P13-14).
pub fn close_session(
    sessions: &SessionRegistry,
    writer: &SidecarWriter,
    session_id: &str,
) -> Result<(), IpcError> {
    let session = sessions.get(session_id)?;
    sessions.close(session_id);
    if let Some(image) = session.image_path() {
        writer
            .flush(image, FLUSH_TIMEOUT)
            .map_err(|_| IpcError::new(ErrorCode::SidecarWrite))?;
    }
    Ok(())
}
