//! T-P13-07 — `dev://sidecar-state` wire format and writer wiring (REQ-P13-14).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use literaw_app::ipc::events::check_event_size;
use literaw_app::session::events::{DevSidecarState, watch_sidecar};
use literaw_io::sidecar::{SidecarError, SidecarWriter, WritePolicy};
use tauri_specta::Event;

// TC-INT-IO-004: a failing write reaches the event as `unsaved` + reason, camelCase on the wire.
#[test]
fn failed_write_emits_unsaved_event() {
    let writer = SidecarWriter::with_write_fn(
        Arc::new(|| Duration::ZERO),
        Arc::new(|_: &Path, _: &[u8], _| Err(SidecarError::Write(ErrorKind::StorageFull))),
    );
    let image = Path::new("IMG_0001.RAF");
    let seen: Arc<Mutex<Vec<DevSidecarState>>> = Arc::default();
    let sink = seen.clone();
    watch_sidecar(&writer, image, "s_1".to_owned(), move |e| {
        sink.lock().unwrap().push(e);
    });
    writer.submit(image, Arc::new(b"{}\n".to_vec()), WritePolicy::Immediate);
    writer.tick();

    assert_eq!(DevSidecarState::NAME, "dev://sidecar-state");
    let wire: Vec<_> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|e| {
            check_event_size(e).unwrap();
            serde_json::to_value(e).unwrap()
        })
        .collect();
    let event = |state: &str, reason: Option<&str>| serde_json::json!({"sessionId": "s_1", "state": state, "reason": reason, "savedAt": null});
    assert_eq!(
        wire,
        [
            event("saved", None),
            event("saving", None),
            event("unsaved", Some("disk_full")),
        ]
    );
}
