//! SPEC-L04 context selection, application and local preset recommendations.

pub mod apply;
pub mod commands;
pub mod order;

use std::sync::OnceLock;

use literaw_io::context::ContextCatalog;

use crate::ipc::error::{ErrorCode, IpcError};

pub(crate) fn catalog() -> Result<&'static ContextCatalog, IpcError> {
    static CATALOG: OnceLock<Option<ContextCatalog>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            let loaded = ContextCatalog::load_bundled();
            if loaded.is_err() {
                tracing::warn!(
                    field = "catalog",
                    reason = "invalid",
                    "context catalog unavailable"
                );
            }
            loaded.ok().map(|loaded| loaded.catalog)
        })
        .as_ref()
        .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))
}
