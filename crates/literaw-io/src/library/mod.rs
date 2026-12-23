//! Library cache (SPEC-U02): `index.db` holds nothing that sidecars cannot rebuild.

mod index;
mod migrate;

pub use index::{IndexError, LibraryIndex};
pub use migrate::SCHEMA_VERSION;
