//! SPEC-L04 metadata-only selection and local preset recommendations.

pub mod commands;
pub mod order;

use std::sync::OnceLock;

use literaw_io::context::ContextCatalog;

use crate::ipc::error::{ErrorCode, IpcError};

pub(crate) fn catalog() -> Result<&'static ContextCatalog, IpcError> {
    static CATALOG: OnceLock<Option<ContextCatalog>> = OnceLock::new();
    CATALOG
        .get_or_init(|| match ContextCatalog::load_bundled() {
            Ok(loaded) => Some(loaded.catalog),
            Err(_) => {
                tracing::warn!(
                    field = "catalog",
                    reason = "invalid",
                    "context catalog unavailable"
                );
                None
            }
        })
        .as_ref()
        .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))
}
