//! SPEC-P13 sidecar `<image>.literaw.json`: document types, migrations, schema and atomic writes.
mod doc;
mod history;
mod load;
mod lock;
mod migrate;
mod schema;
mod snapshot;
mod write;

pub use doc::*;
pub use history::{
    COALESCE_WINDOW, HISTORY_MIN_ENTRIES, HISTORY_PERSIST_DEFAULT, HISTORY_PERSIST_MAX,
    HISTORY_RAM_BYTES, ParamChangeLite, PatchError, RecordResult, apply_ops, inverse_ops,
    ops_from_change,
};
pub use load::{LoadWarning, Loaded, MAX_SIDECAR_BYTES, Recovered, load, load_recovering};
pub use lock::{
    FileSoftLock, LOCK_HEARTBEAT_INTERVAL, LOCK_SUFFIX, LOCK_TTL, LockClock, LockError, LockGuard,
    LockInfo, SoftLock, SystemLockClock, lock_path,
};
pub use migrate::*;
pub use schema::{SIDECAR_SCHEMA_JSON, SIDECAR_SCHEMA_VERSION};
pub use snapshot::{MAX_SNAPSHOTS, RESET_ALL_LABEL, SNAPSHOT_RESTORE_LABEL, SnapshotError};
pub use write::{
    AUTOSAVE_DEBOUNCE, AUTOSAVE_MAX_WAIT, ORPHAN_TMP_AGE, SIDECAR_SUFFIX, SidecarState,
    SidecarWriter, WRITER_IO_THREADS, WritePolicy, WriteReport, WriterClock, backup_path,
    sidecar_path, sweep_temp, write_atomic,
};
