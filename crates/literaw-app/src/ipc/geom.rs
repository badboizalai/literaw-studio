//! IPC SPEC-P10 (kiểu, không chứa `u64`/`i64` — DEC-162). Command đăng ký ở `ipc::commands` ở task sau.

use literaw_core::geom::CropRect;
use literaw_core::optics::LensMatchReason;

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomMapRequest {
    pub session_id: String,
    pub points: Vec<[f64; 2]>,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomMapResponse {
    pub points: Vec<Option<[f64; 2]>>,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomRotateRequest {
    pub session_id: String,
    pub delta: u16,
    pub flip_h: bool,
    pub flip_v: bool,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomFitCropRequest {
    pub session_id: String,
    pub aspect: Option<f64>,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct LensListRequest {
    pub session_id: String,
    pub mount: Option<String>,
    pub query: Option<String>,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct LensProfileItem {
    pub profile_id: String,
    pub display_name: String,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct LensListResponse {
    pub profiles: Vec<LensProfileItem>,
}

/// `geom_fit_crop` trả `CropRect`; `LensMatchReason` dùng chung với `LensMatch` ở core.
#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct GeomFitCropResponse {
    pub crop: CropRect,
    pub reason: Option<LensMatchReason>,
}

// TC-UNIT-GEO-006: tên trường IPC khớp contract `geom_ipc.schema.json` (camelCase).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_request_keys_are_camel_case() {
        let req = GeomRotateRequest {
            session_id: "s".into(),
            delta: 90,
            flip_h: true,
            flip_v: false,
        };
        let v = serde_json::to_value(&req).expect("serialize");
        for key in ["sessionId", "delta", "flipH", "flipV"] {
            assert!(v.get(key).is_some(), "missing key {key}");
        }
    }
}
