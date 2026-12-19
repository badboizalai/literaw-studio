//! `ExportSettings` (REQ-P12-01). Rust is the source of truth for the JSON Schema (DEC-012); the
//! camelCase wire shape follows `contracts/export_types.rs`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(extend("$id" = "https://literaw.studio/schemas/export-settings/1.json"))]
pub struct ExportSettings {
    pub format: Format,
    pub color_space: ColorSpace,
    #[serde(default = "yes")]
    pub embed_icc: bool,
    #[serde(default)]
    pub resize: ResizeSpec,
    #[serde(default)]
    pub sharpen: SharpenSpec,
    #[serde(default)]
    pub metadata: MetadataSpec,
    pub destination: Destination,
    /// Grammar: `contracts/filename-template.md`.
    #[serde(default = "default_template")]
    #[schemars(length(min = 1, max = 200))]
    pub filename_template: String,
    #[serde(default)]
    pub overwrite: Overwrite,
    /// Value of the `{preset}` token.
    #[serde(default)]
    pub preset_id: Option<String>,
}

fn yes() -> bool {
    true
}

fn default_template() -> String {
    "{original}".into()
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Format {
    Jpeg {
        #[schemars(range(min = 1, max = 100))]
        quality: u8,
        #[serde(default)]
        subsampling: Subsampling,
        #[serde(default)]
        progressive: bool,
    },
    Tiff {
        bits: Bits,
        #[serde(default)]
        compression: TiffCompression,
    },
    Png {
        bits: Bits,
    },
    /// Only valid with feature `export-avif` and `colorSpace` ∈ {srgb, displayP3} (REQ-P12-07).
    Avif {
        #[schemars(range(min = 1, max = 100))]
        quality: u8,
        bits: AvifBits,
    },
}

/// `auto`: quality ≥ 90 → 4:4:4, otherwise 4:2:0.
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Subsampling {
    #[default]
    Auto,
    S444,
    S422,
    S420,
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
pub enum Bits {
    #[serde(rename = "8")]
    B8,
    #[serde(rename = "16")]
    B16,
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
pub enum AvifBits {
    #[serde(rename = "8")]
    B8,
    #[serde(rename = "10")]
    B10,
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub enum TiffCompression {
    None,
    #[default]
    Lzw,
    Deflate,
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ColorSpace {
    Srgb,
    DisplayP3,
    AdobeRgb,
    Rec2020,
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResizeSpec {
    #[serde(default)]
    pub mode: ResizeMode,
    /// BR-022.
    #[serde(default)]
    pub allow_upscale: bool,
    #[serde(default = "dpi300")]
    #[schemars(range(min = 1, max = 2400))]
    pub dpi: u16,
}

fn dpi300() -> u16 {
    300
}

impl Default for ResizeSpec {
    fn default() -> Self {
        Self {
            mode: ResizeMode::None,
            allow_upscale: false,
            dpi: dpi300(),
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq, Default)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ResizeMode {
    #[default]
    None,
    LongEdge {
        #[schemars(range(min = 1, max = 65000))]
        px: u32,
    },
    ShortEdge {
        #[schemars(range(min = 1, max = 65000))]
        px: u32,
    },
    /// Fit inside the box, keep the aspect ratio.
    WidthHeight {
        #[schemars(range(min = 1, max = 65000))]
        w: u32,
        #[schemars(range(min = 1, max = 65000))]
        h: u32,
    },
    Percent {
        #[schemars(extend("exclusiveMinimum" = 0, "maximum" = 400))]
        pct: f32,
    },
    Megapixels {
        #[schemars(extend("exclusiveMinimum" = 0, "maximum" = 400))]
        mp: f32,
    },
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SharpenSpec {
    #[serde(rename = "for")]
    pub for_: SharpenFor,
    pub amount: SharpenAmount,
    #[serde(default = "yes")]
    pub skin_protect: bool,
}

impl Default for SharpenSpec {
    fn default() -> Self {
        Self {
            for_: SharpenFor::Screen,
            amount: SharpenAmount::Standard,
            skin_protect: true,
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SharpenFor {
    None,
    Screen,
    Matte,
    Glossy,
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SharpenAmount {
    Low,
    Standard,
    High,
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MetadataSpec {
    pub policy: MetadataPolicy,
}

impl Default for MetadataSpec {
    fn default() -> Self {
        Self {
            policy: MetadataPolicy::AllExceptGps,
        }
    }
}

/// `contracts/metadata-mapping.md`.
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum MetadataPolicy {
    All,
    AllExceptGps,
    CopyrightOnly,
    None,
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Destination {
    /// Only in local settings/presets — never logged.
    Folder {
        #[schemars(length(min = 1))]
        path: String,
    },
    SameAsSource,
    /// Next to the source image.
    Subfolder {
        #[schemars(length(min = 1, max = 64))]
        name: String,
    },
}

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Overwrite {
    #[default]
    Rename,
    Skip,
    Ask,
}

/// Content of `contracts/export-settings.schema.json`.
#[must_use]
pub fn export_settings_schema_json() -> String {
    let schema = schemars::schema_for!(ExportSettings);
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}
