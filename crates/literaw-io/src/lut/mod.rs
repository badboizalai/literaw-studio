//! SPEC-P08 T-P08-01: bản ghi thư viện LUT (`luts/index.json`, schema `lut_record.v1`).

pub mod cube;
pub mod hald;
pub mod lutbin;

/// Không gian đầu vào của LUT (thuộc bản ghi thư viện, không thuộc DevelopParams).
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
    specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum LutInputSpace {
    /// Mặc định cho `.cube` nhập và Hald.
    DisplaySrgb,
    DisplayRec709G24,
    /// Nội bộ (film sim/look dựng sẵn).
    SceneLogLiteraw,
}

/// Bản ghi thư viện. id: `u_<16 hex>` (người dùng) | `b_<tên>` (dựng sẵn).
#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct LutRecord {
    pub id: String,
    pub name: String,
    pub kind: LutKind,
    pub size3d: Option<u32>,
    pub size1d: Option<u32>,
    pub input_space: LutInputSpace,
    pub source_format: LutSourceFormat,
    pub builtin: bool,
    /// RFC 3339.
    pub imported_at: Option<String>,
    /// Bắt buộc với builtin.
    pub license_note: Option<String>,
}

#[derive(
    Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum LutKind {
    Lut1d,
    Lut3d,
    Shaper3d,
}

#[derive(
    Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum LutSourceFormat {
    Cube,
    HaldPng,
    HaldTiff,
    Builtin,
}
