//! `MetadataWriter`: EXIF/XMP of an exported file by policy (REQ-P12-10, -11, -22).
//! `contracts/metadata-mapping.md`. Container placement (APP1, `eXIf`, tag 700…) is the encoders'.

mod read;
mod table;
mod write;
mod xmp;

pub use read::read_exif;
pub use table::{EXIF_TABLE, Row, Rule, Sel, XMP_TABLE};

/// What the source image says about itself.
#[derive(Clone, Debug, Default)]
pub struct SourceMeta {
    /// From [`read_exif`] (primary image only).
    pub exif: Vec<exif::Field>,
    pub xmp: SourceXmp,
}

/// Source XMP and sidecar `meta` fields the export may carry (mapping §2).
#[derive(Clone, Debug, Default)]
pub struct SourceXmp {
    /// 0–5, from the sidecar.
    pub rating: Option<u8>,
    /// English colour name, from the sidecar.
    pub label: Option<String>,
    pub creator: Vec<String>,
    pub rights: Option<String>,
    pub marked: Option<bool>,
    /// `exif:GPS*` properties: (local name, value), e.g. `("GPSLatitude", "10,46.5N")`.
    pub gps: Vec<(String, String)>,
    pub location: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
}

/// TIFF-structured EXIF (as in APP1 after `Exif\0\0`, or PNG `eXIf`) and a UTF-8 XMP packet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EncodedMetadata {
    pub exif: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
}

pub struct MetadataWriter;

/// Strings kept from the source must be valid UTF-8 text with no path in them (mapping §1, §4).
fn clean_text(s: &str) -> bool {
    !has_path(s)
        && !s
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
}

// shortcut: detects drive letters, UNC and common home roots only; widen if a leak shows up.
fn has_path(s: &str) -> bool {
    let b = s.as_bytes();
    let drive = b.windows(3).enumerate().any(|(i, w)| {
        w[0].is_ascii_alphabetic()
            && w[1] == b':'
            && matches!(w[2], b'\\' | b'/')
            && (i == 0 || !b[i - 1].is_ascii_alphanumeric())
    });
    drive || s.contains("\\\\") || s.contains("/home/") || s.contains("/Users/")
}
