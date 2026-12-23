//! `dev_compare_set`, `geom_view_map` (SPEC-U04 `contracts/ipc-view.md`).

use literaw_core::compare::{CompareBase, CompareMode, ViewCrop};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use tauri::State;

use super::error::{ErrorCode, IpcError};
use super::guard::{ipc_guard, ipc_guard_with_request};
use super::version::SessionRegistry;

/// A [`CompareMode`] checked in the command, so a bad one is an `E_INVALID_ARG` with its path.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct CompareModeArg(#[specta(type = CompareMode)] Value);

/// A [`CompareBase`], checked like [`CompareModeArg`].
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct CompareBaseArg(#[specta(type = CompareBase)] Value);

/// Response of `geom_view_map`.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GeomViewMap {
    /// Row-major 3×3, frame O → frame V, both in 0..1.
    pub o_to_v: [f32; 9],
    pub crop: ViewCrop,
    /// `paramsVersion` of the geometry.
    pub version: u32,
}

fn parse<T: DeserializeOwned>(value: &Value, path: &'static str) -> Result<T, IpcError> {
    T::deserialize(value).map_err(|_| IpcError::new(ErrorCode::InvalidArg).with_param("path", path))
}

/// Prepares, shows or drops the Before frame of a session.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_ARG{path:"mode"|"base"}`.
#[tauri::command]
pub async fn dev_compare_set(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mode: CompareModeArg,
    base: CompareBaseArg,
) -> Result<(), IpcError> {
    ipc_guard_with_request("dev_compare_set", &(&session_id, &mode, &base), || async {
        let session = sessions.get(&session_id)?;
        session.set_compare(parse(&mode.0, "mode")?, parse(&base.0, "base")?);
        Ok::<_, IpcError>(())
    })
    .await
}

/// Matrix that places frame O (masks) on the displayed frame V, and the crop.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_STATE` before its image is decoded.
#[tauri::command]
pub async fn geom_view_map(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<GeomViewMap, IpcError> {
    ipc_guard("geom_view_map", || async {
        let (o_to_v, crop, version) = sessions.get(&session_id)?.view_map()?;
        Ok::<_, IpcError>(GeomViewMap {
            o_to_v,
            crop,
            version,
        })
    })
    .await
}

// TC-INT-VIEW-001 (IPC half), over the mock runtime.
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::session::edit_session::EditSession;
    use literaw_core::compare::SourceFrame;
    use literaw_core::graph::Roi;
    use literaw_core::params::{DevelopParams, ParamStore, SourceKind};
    use serde_json::json;
    use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
    use tauri::webview::InvokeRequest;
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

    #[test]
    fn commands_validate_and_leave_the_params_alone() {
        let sessions = SessionRegistry::default();
        let (history, changes) = std::sync::mpsc::channel();
        let view = Roi {
            x: 0,
            y: 0,
            w: 64,
            h: 64,
        };
        sessions.open(EditSession::new(
            "s1",
            "img1",
            ParamStore::new(DevelopParams::default(), SourceKind::Raw),
            (view, 1),
            history,
            |_| {},
        ));
        let app = mock_builder()
            .manage(sessions)
            .invoke_handler(tauri::generate_handler![dev_compare_set, geom_view_map])
            .build(mock_context(noop_assets()))
            .unwrap();
        let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .build()
            .unwrap();
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        let call = |cmd: &str, body: Value| -> Result<Value, Value> {
            get_ipc_response(
                &webview,
                InvokeRequest {
                    cmd: cmd.into(),
                    callback: tauri::ipc::CallbackFn(0),
                    error: tauri::ipc::CallbackFn(1),
                    url: url.parse().unwrap(),
                    body: body.into(),
                    headers: tauri::http::HeaderMap::default(),
                    invoke_key: INVOKE_KEY.to_string(),
                },
            )
            .map(|body| body.deserialize().unwrap())
        };
        let set = |id: &str, mode: Value, base: Value| {
            call(
                "dev_compare_set",
                json!({"sessionId": id, "mode": mode, "base": base}),
            )
        };

        let session = app.state::<SessionRegistry>().get("s1").unwrap();
        set("s1", json!("show"), json!("pre_retouch")).unwrap();
        assert!(session.compare().next_job(false).is_some());
        assert_eq!(session.version(), 0);
        assert!(changes.try_recv().is_err(), "no History entry");
        // An edit reaches the Before frame through the session.
        session
            .set_params(&json!({"tone": {"shadows": 5}}), None, None)
            .unwrap();
        let before = session.compare().next_job(false).unwrap();
        assert_eq!((before.job.req.rev, before.params.tone.shadows), (1, 5));
        set("s1", json!("off"), json!("original")).unwrap();
        assert!(before.job.cancel.is_cancelled());

        for (mode, base, path) in [
            (json!("split"), json!("original"), "mode"),
            (json!(1), json!("original"), "mode"),
            (json!("show"), json!("snapshot"), "base"),
        ] {
            let err = set("s1", mode, base).unwrap_err();
            assert_eq!(err["code"], "E_INVALID_ARG");
            assert_eq!(err["params"]["path"], path);
        }
        let err = set("nope", json!("show"), json!("original")).unwrap_err();
        assert_eq!(err["code"], "E_NOT_FOUND");

        let map = |id: &str| call("geom_view_map", json!({"sessionId": id}));
        assert_eq!(map("nope").unwrap_err()["code"], "E_NOT_FOUND");
        assert_eq!(map("s1").unwrap_err()["code"], "E_INVALID_STATE");
        session.set_source_frame(SourceFrame {
            size: (64, 48),
            exif: 1,
            focal_35mm: None,
        });
        session
            .set_params(
                &json!({"geometry": {"crop": {"x": 0.5, "w": 0.5}}}),
                None,
                None,
            )
            .unwrap();
        let out = map("s1").unwrap();
        assert_eq!(out["version"], 2);
        assert_eq!(out["crop"], json!({"x": 0.5, "y": 0.0, "w": 0.5, "h": 1.0}));
        let m: Vec<f64> = serde_json::from_value(out["oToV"].clone()).unwrap();
        let want = [2.0, 0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        assert_eq!(m.len(), 9);
        assert!(
            m.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6),
            "{m:?}"
        );
    }
}
