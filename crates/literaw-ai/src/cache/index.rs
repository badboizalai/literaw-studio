//! The `ai_cache` table, kept in the library's SQLite file next to the thumbnail cache.
//!
//! A connection is opened per call: `LibraryIndex` may rename a damaged database at any time, and
//! an open handle would block that on Windows.

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, params};

pub(super) fn open(db: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(db)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS ai_cache (
            key BLOB PRIMARY KEY, bytes INTEGER NOT NULL, last_used INTEGER NOT NULL)",
    )?;
    Ok(conn)
}

pub(super) fn upsert(
    conn: &Connection,
    key: &[u8; 32],
    bytes: u64,
    last_used: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO ai_cache (key, bytes, last_used) VALUES (?1, ?2, ?3)",
        params![key, i64::try_from(bytes).unwrap_or(i64::MAX), last_used],
    )?;
    Ok(())
}

/// Keeps the `last_used` of a row that already exists.
pub(super) fn insert_missing(
    conn: &Connection,
    key: &[u8; 32],
    bytes: u64,
    last_used: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO ai_cache (key, bytes, last_used) VALUES (?1, ?2, ?3)",
        params![key, i64::try_from(bytes).unwrap_or(i64::MAX), last_used],
    )?;
    Ok(())
}

pub(super) fn remove(conn: &Connection, key: &[u8; 32]) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM ai_cache WHERE key = ?1", params![key])?;
    Ok(())
}

pub(super) fn clear(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM ai_cache", [])?;
    Ok(())
}

/// The least recently used keys whose removal brings the total down to `max_bytes`.
pub(super) fn over_limit(conn: &Connection, max_bytes: u64) -> rusqlite::Result<Vec<[u8; 32]>> {
    let mut stmt = conn.prepare("SELECT key, bytes FROM ai_cache ORDER BY last_used DESC")?;
    let mut rows = stmt.query([])?;
    let mut total = 0_u64;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        total = total.saturating_add(u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0));
        if total > max_bytes {
            out.push(row.get(0)?);
        }
    }
    Ok(out)
}
