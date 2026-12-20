//! `contracts/metadata-mapping.md` §1–§2 as data. Row labels and cells are compared verbatim with
//! the md by `tests/export_metadata.rs`; nothing outside these rows is ever written (REQ-P12-11).

use crate::export::settings::MetadataPolicy;
use exif::{Context, Tag};

/// One md cell: **G** keep from source, **V** write a new value, **—** drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Keep,
    Rewrite,
    Drop,
}

/// Which source fields a row covers.
#[derive(Clone, Copy, Debug)]
pub enum Sel {
    Tags(&'static [Tag]),
    /// Every tag of the GPS IFD.
    GpsIfd,
    /// Not addressable by tag: IFD1 is never read (`read_exif`), XMP rows are applied in `xmp.rs`.
    Other,
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub label: &'static str,
    pub sel: Sel,
    /// Indexed by [`col`]: `all`, `allExceptGps`, `copyrightOnly`, `none`.
    pub rules: [Rule; 4],
}

pub const fn col(p: MetadataPolicy) -> usize {
    match p {
        MetadataPolicy::All => 0,
        MetadataPolicy::AllExceptGps => 1,
        MetadataPolicy::CopyrightOnly => 2,
        MetadataPolicy::None => 3,
    }
}

use Rule::{Drop as D, Keep as G, Rewrite as V};

const STD: [Rule; 4] = [G, G, D, D];
const NEVER: [Rule; 4] = [D, D, D, D];

pub const EXIF_TABLE: &[Row] = &[
    Row {
        label: "Make, Model, LensMake, LensModel",
        sel: Sel::Tags(&[Tag::Make, Tag::Model, Tag::LensMake, Tag::LensModel]),
        rules: STD,
    },
    Row {
        label: "ExposureTime, FNumber, ISO, FocalLength, FocalLengthIn35mm, ExposureBias, ExposureProgram, MeteringMode, Flash, WhiteBalance",
        sel: Sel::Tags(&[
            Tag::ExposureTime,
            Tag::FNumber,
            Tag::PhotographicSensitivity,
            Tag::FocalLength,
            Tag::FocalLengthIn35mmFilm,
            Tag::ExposureBiasValue,
            Tag::ExposureProgram,
            Tag::MeteringMode,
            Tag::Flash,
            Tag::WhiteBalance,
        ]),
        rules: STD,
    },
    Row {
        label: "DateTimeOriginal, OffsetTimeOriginal, SubSecTimeOriginal",
        sel: Sel::Tags(&[
            Tag::DateTimeOriginal,
            Tag::OffsetTimeOriginal,
            Tag::SubSecTimeOriginal,
        ]),
        rules: STD,
    },
    Row {
        label: "DateTime (IFD0)",
        sel: Sel::Tags(&[Tag::DateTime]),
        rules: [V, V, D, D],
    },
    Row {
        label: "Artist, Copyright",
        sel: Sel::Tags(&[Tag::Artist, Tag::Copyright]),
        rules: [G, G, G, D],
    },
    Row {
        label: "ImageDescription, UserComment",
        sel: Sel::Tags(&[Tag::ImageDescription, Tag::UserComment]),
        rules: STD,
    },
    Row {
        label: "Orientation",
        sel: Sel::Tags(&[Tag::Orientation]),
        rules: [V, V, V, D],
    },
    Row {
        label: "PixelXDimension, PixelYDimension, ImageWidth/Length (TIFF)",
        // ImageWidth/Length are TIFF structure tags, written by the TIFF encoder.
        sel: Sel::Tags(&[Tag::PixelXDimension, Tag::PixelYDimension]),
        rules: [V, V, V, D],
    },
    Row {
        label: "XResolution, YResolution, ResolutionUnit",
        // `none` writes no EXIF; its density goes to the TIFF tags / JFIF header (encoders).
        sel: Sel::Tags(&[Tag::XResolution, Tag::YResolution, Tag::ResolutionUnit]),
        rules: [V, V, V, V],
    },
    Row {
        label: "Software",
        sel: Sel::Tags(&[Tag::Software]),
        rules: [V, V, V, D],
    },
    Row {
        label: "ColorSpace (ExifIFD)",
        sel: Sel::Tags(&[Tag::ColorSpace]),
        rules: [V, V, D, D],
    },
    Row {
        label: "GPS IFD (mọi tag)",
        sel: Sel::GpsIfd,
        rules: [G, D, D, D],
    },
    Row {
        label: "BodySerialNumber, LensSerialNumber, CameraOwnerName, ImageUniqueID",
        sel: Sel::Tags(&[
            Tag::BodySerialNumber,
            Tag::LensSerialNumber,
            Tag::CameraOwnerName,
            Tag::ImageUniqueID,
        ]),
        rules: [G, D, D, D],
    },
    Row {
        label: "MakerNote",
        sel: Sel::Tags(&[Tag::MakerNote]),
        rules: NEVER,
    },
    Row {
        label: "Thumbnail IFD1",
        sel: Sel::Other,
        rules: NEVER,
    },
    Row {
        label: "DocumentName, HostComputer, mọi trường chứa đường dẫn",
        sel: Sel::Tags(&[DOCUMENT_NAME, HOST_COMPUTER]),
        rules: NEVER,
    },
];

const DOCUMENT_NAME: Tag = Tag(Context::Tiff, 0x010D);
const HOST_COMPUTER: Tag = Tag(Context::Tiff, 0x013C);

pub const XMP_RATING_LABEL: Row = Row {
    label: "`xmp:Rating` (0–5), `xmp:Label` (tên màu tiếng Anh)",
    sel: Sel::Other,
    rules: STD,
};
pub const XMP_COPYRIGHT: Row = Row {
    label: "`dc:creator`, `dc:rights`, `xmpRights:Marked`",
    sel: Sel::Other,
    rules: [G, G, G, D],
};
pub const XMP_CREATOR_TOOL: Row = Row {
    label: "`xmp:CreatorTool` = \"LiteRAW Studio <version>\"",
    sel: Sel::Other,
    rules: [V, V, V, D],
};
pub const XMP_LOCATION: Row = Row {
    label: "`exif:GPS*`, `Iptc4xmpCore:Location`, `photoshop:City/State/Country`",
    sel: Sel::Other,
    rules: [G, D, D, D],
};

pub const XMP_TABLE: &[Row] = &[
    XMP_RATING_LABEL,
    XMP_COPYRIGHT,
    XMP_CREATOR_TOOL,
    XMP_LOCATION,
    Row {
        label: "`crs:*` (Camera Raw), params LiteRAW, lịch sử",
        sel: Sel::Other,
        rules: NEVER,
    },
    Row {
        label: "`xmpMM:*` (DocumentID, History)",
        sel: Sel::Other,
        rules: NEVER,
    },
];

/// The row of a source field, if any. Anything without a row is dropped.
pub fn exif_row(tag: Tag) -> Option<&'static Row> {
    EXIF_TABLE.iter().find(|r| match r.sel {
        Sel::Tags(tags) => tags.contains(&tag),
        Sel::GpsIfd => tag.context() == Context::Gps,
        Sel::Other => false,
    })
}
