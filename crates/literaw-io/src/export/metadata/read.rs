//! Source EXIF via kamadak-exif (TIFF-based RAW, JPEG, PNG, HEIF, WebP).

use exif::{Field, In, Reader};

/// Fields of the primary image only: thumbnail IFD1 is dropped here, so it can never be copied.
///
/// # Errors
/// Unknown container or malformed EXIF.
pub fn read_exif(data: &[u8]) -> Result<Vec<Field>, exif::Error> {
    let exif = Reader::new().read_from_container(&mut std::io::Cursor::new(data))?;
    Ok(exif
        .fields()
        .filter(|f| f.ifd_num == In::PRIMARY)
        .cloned()
        .collect())
}
