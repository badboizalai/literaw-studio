//! Library cache (SPEC-U02): `index.db` holds nothing that sidecars cannot rebuild.

mod index;
mod migrate;
mod path_norm;
mod scan;

pub use index::{IndexError, LibraryIndex};
pub use migrate::SCHEMA_VERSION;
pub use path_norm::{folder_id, image_id, normalize};
pub use scan::{Scan, ScanDiff, ScanError, kind_of, scan_folder};
