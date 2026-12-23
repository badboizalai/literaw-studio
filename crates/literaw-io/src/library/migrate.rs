//! Connection setup, health check and `user_version` migrations.

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, TransactionBehavior};

/// `MIGRATIONS[n]` upgrades `user_version` n to n + 1.
const MIGRATIONS: &[&str] = &[include_str!("schema.sql")];

/// `user_version` written by this build.
pub const SCHEMA_VERSION: usize = MIGRATIONS.len();

const BUSY_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) enum OpenError {
    /// The file is damaged, foreign, newer or locked: set it aside and start over.
    Unusable,
    /// Disk full, permissions, ...: the file may be fine, so leave it alone.
    Other(rusqlite::Error),
}

impl From<rusqlite::Error> for OpenError {
    fn from(e: rusqlite::Error) -> Self {
        let code = match &e {
            // `sqlite_error_code` is `None` for errors that point into the SQL.
            rusqlite::Error::SqlInputError { error, .. } => Some(error.code),
            _ => e.sqlite_error_code(),
        };
        match code {
            Some(
                ErrorCode::NotADatabase
                | ErrorCode::DatabaseCorrupt
                | ErrorCode::DatabaseBusy
                | ErrorCode::DatabaseLocked
                // Plain SQLITE_ERROR: a migration clashing with a foreign schema.
                | ErrorCode::Unknown,
            ) => Self::Unusable,
            _ => Self::Other(e),
        }
    }
}

pub(super) fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")
}

/// Opens (or creates) the database at `path`, checks it and migrates it.
pub(super) fn open(path: &Path) -> Result<Connection, OpenError> {
    let mut conn = Connection::open(path)?;
    configure(&conn)?;
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    // shortcut: quick_check reads the whole file; move it off the startup path if
    // TC-PERF-LIB shows slow opens with a multi-GB thumbnail cache.
    let check: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if check != "ok" {
        return Err(OpenError::Unusable);
    }
    migrate(&mut conn)?;
    Ok(conn)
}

pub(super) fn migrate(conn: &mut Connection) -> Result<(), OpenError> {
    let version = |c: &Connection| c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
    if usize::try_from(version(conn)?) == Ok(SCHEMA_VERSION) {
        return Ok(());
    }
    // IMMEDIATE + re-read: two processes may create the file at the same time.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let from = usize::try_from(version(&tx)?).map_err(|_| OpenError::Unusable)?;
    for sql in MIGRATIONS.get(from..).ok_or(OpenError::Unusable)? {
        tx.execute_batch(sql)?;
    }
    tx.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))?;
    tx.commit()?;
    Ok(())
}
