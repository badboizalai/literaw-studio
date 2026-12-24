//! Folder scanner (SPEC-U02 §2.2): list supported files, upsert them in batches
//! and report what changed since the last scan (F5/focus, REQ-U02-23).
//!
//! Each directory is its own `folders` row, so a file keeps one `folder_id`
//! whether it was reached directly or through a recursive scan.

use std::collections::HashMap;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use icu_normalizer::ComposingNormalizerBorrowed;
use rusqlite::{Connection, params};

use super::index::{IndexError, LibraryIndex};
use super::path_norm::{folder_id, image_id, normalize};

const BATCH: usize = 500;

/// Messages never carry a path (REQ-U02-26).
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("cannot read folder: {:?}", .0.kind())]
    Io(#[from] io::Error),
    #[error(transparent)]
    Index(#[from] IndexError),
}

/// Image ids that differ from the previous scan.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ScanDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
}

#[derive(Debug)]
pub struct Scan {
    pub folder_id: String,
    pub diff: ScanDiff,
}

struct Entry {
    id: String,
    name: String,
    ext: String,
    kind: &'static str,
    stamp: Stamp,
}

/// What a refresh compares.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    size: i64,
    mtime: i64,
    /// `Some` when `<file>.literaw.json` exists.
    sidecar_mtime: Option<i64>,
}

struct Listing {
    entries: Vec<Entry>,
    subdirs: Vec<PathBuf>,
    /// `false`: some entry could not be read, so a missing file proves nothing.
    complete: bool,
}

/// Scans `dir` (and, if `recursive`, its visible subfolders, without following
/// directory links) into the index.
///
/// # Errors
/// `dir` itself cannot be read (nothing is removed then), or the index fails.
pub fn scan_folder(index: &LibraryIndex, dir: &Path, recursive: bool) -> Result<Scan, ScanError> {
    let root = std::path::absolute(dir)?;
    let mut diff = ScanDiff::default();
    let listing = list(&root)?;
    let mut pending = listing.subdirs.clone();
    store(index, &root, listing, Some(recursive), &mut diff)?;
    if recursive {
        while let Some(sub) = pending.pop() {
            // An unreadable subfolder keeps its rows.
            let Ok(listing) = list(&sub) else {
                tracing::warn!("library scan skipped a subfolder");
                continue;
            };
            pending.extend(listing.subdirs.iter().cloned());
            store(index, &sub, listing, None, &mut diff)?;
        }
        drop_deleted_subfolders(index, &root, &mut diff)?;
    }
    Ok(Scan {
        folder_id: folder_id(&root),
        diff,
    })
}

/// Index kind of a lower-case extension; `None` if the library ignores it.
#[must_use]
pub fn kind_of(ext: &str) -> Option<&'static str> {
    match ext {
        "raf" | "arw" | "sr2" | "cr2" | "cr3" | "nef" | "nrw" | "rw2" | "orf" | "dng" => {
            Some("raw")
        }
        "jpg" | "jpeg" => Some("jpeg"),
        "tif" | "tiff" => Some("tiff"),
        "png" => Some("png"),
        _ => None,
    }
}

fn is_hidden(name: &str, meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM
        if meta.file_attributes() & 0x6 != 0 {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = meta;
    name.starts_with('.')
}

fn unix_ms(time: io::Result<SystemTime>) -> i64 {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn list(dir: &Path) -> io::Result<Listing> {
    let mut complete = true;
    let mut subdirs = Vec::new();
    let mut files = Vec::new();
    let mut sidecars = HashMap::new();
    for entry in fs::read_dir(dir)? {
        let read = entry.and_then(|e| {
            let link = e.file_type()?.is_symlink();
            let meta = if link {
                fs::metadata(e.path())?
            } else {
                e.metadata()?
            };
            Ok((e, link, meta))
        });
        let (entry, link, meta) = match read {
            Ok(read) => read,
            // Deleted while listing, or a dangling link.
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                complete = false;
                continue;
            }
        };
        // shortcut: names that are not valid Unicode are skipped, the index
        // stores TEXT; store a BLOB if users report missing files.
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if let Some(image) = name.strip_suffix(".literaw.json") {
            sidecars.insert(image.to_owned(), unix_ms(meta.modified()));
        } else if is_hidden(&name, &meta) {
            // Skipped, folders included.
        } else if meta.is_dir() {
            if !link {
                subdirs.push(entry.path());
            }
        } else if let Some(ext) = Path::new(&name).extension().and_then(|e| e.to_str()) {
            let ext = ext.to_ascii_lowercase();
            if let Some(kind) = kind_of(&ext) {
                files.push((entry.path(), name, ext, kind, meta));
            }
        }
    }
    let entries = files
        .into_iter()
        .map(|(path, name, ext, kind, meta)| Entry {
            id: image_id(&path),
            stamp: Stamp {
                size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
                mtime: unix_ms(meta.modified()),
                sidecar_mtime: sidecars.get(&name).copied(),
            },
            name,
            ext,
            kind,
        })
        .collect();
    Ok(Listing {
        entries,
        subdirs,
        complete,
    })
}

/// `recursive` is `Some` for the folder the user asked for.
fn store(
    index: &LibraryIndex,
    dir: &Path,
    listing: Listing,
    recursive: Option<bool>,
    diff: &mut ScanDiff,
) -> Result<(), IndexError> {
    let folder = folder_id(dir);
    let path = normalize(dir);
    let now = unix_ms(Ok(SystemTime::now()));
    let id = folder.clone();
    let mut known = index.write(move |c| {
        c.execute(
            "INSERT INTO folders (id, path, last_scan, recursive)
             VALUES (?1, ?2, ?3, ifnull(?4, 0))
             ON CONFLICT(id) DO UPDATE SET last_scan = ?3, recursive = ifnull(?4, recursive)",
            params![id, path, now, recursive],
        )?;
        stamps(c, &id)
    })?;

    let mut upserts = Vec::new();
    for entry in listing.entries {
        match known.remove(&entry.id) {
            Some(stamp) if stamp == entry.stamp => continue,
            Some(_) => diff.changed.push(entry.id.clone()),
            None => diff.added.push(entry.id.clone()),
        }
        upserts.push(entry);
    }
    while !upserts.is_empty() {
        let rest = upserts.split_off(upserts.len().min(BATCH));
        let batch = std::mem::replace(&mut upserts, rest);
        let folder = folder.clone();
        index.write(move |c| upsert(c, &folder, &batch))?;
    }

    let removed: Vec<String> = if listing.complete {
        known.into_keys().collect()
    } else {
        Vec::new()
    };
    for batch in removed.chunks(BATCH) {
        let batch = batch.to_vec();
        index.write(move |c| {
            let tx = c.transaction()?;
            for id in &batch {
                tx.prepare_cached("DELETE FROM images WHERE id = ?1")?
                    .execute([id])?;
            }
            tx.commit()
        })?;
    }
    diff.removed.extend(removed);

    index.write(move |c| {
        c.execute(
            "UPDATE folders SET image_count =
               (SELECT count(*) FROM images WHERE folder_id = ?1) WHERE id = ?1",
            [folder],
        )
    })?;
    Ok(())
}

fn stamps(c: &Connection, folder: &str) -> rusqlite::Result<HashMap<String, Stamp>> {
    c.prepare_cached(
        "SELECT id, src_size, src_mtime, sidecar_mtime FROM images WHERE folder_id = ?1",
    )?
    .query_map([folder], |r| {
        let stamp = Stamp {
            size: r.get(1)?,
            mtime: r.get(2)?,
            sidecar_mtime: r.get(3)?,
        };
        Ok((r.get(0)?, stamp))
    })?
    .collect()
}

/// A changed source file loses its derived metadata (REQ-U02-07); rating, flag
/// and label stay. Never `INSERT OR REPLACE`: it would cascade to `thumbs`.
fn upsert(c: &mut Connection, folder: &str, batch: &[Entry]) -> rusqlite::Result<()> {
    let nfc = ComposingNormalizerBorrowed::new_nfc();
    let tx = c.transaction()?;
    {
        let mut reset = tx.prepare_cached(
            "UPDATE images SET fast_hash = NULL, make = NULL, model = NULL, lens = NULL,
               iso = NULL, shutter = NULL, aperture = NULL, focal = NULL,
               capture_time = ?3, capture_time_estimated = 1,
               width = NULL, height = NULL, orientation = NULL,
               error_code = NULL, crash_marked = 0
             WHERE id = ?1 AND (src_size != ?2 OR src_mtime != ?3)",
        )?;
        let mut insert = tx.prepare_cached(
            "INSERT INTO images (id, folder_id, filename, filename_nfc, ext, kind,
               src_size, src_mtime, capture_time, has_sidecar, sidecar_mtime)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9 IS NOT NULL, ?9)
             ON CONFLICT(id) DO UPDATE SET
               src_size = ?7, src_mtime = ?8, has_sidecar = ?9 IS NOT NULL, sidecar_mtime = ?9",
        )?;
        for e in batch {
            let Stamp {
                size,
                mtime,
                sidecar_mtime,
            } = e.stamp;
            reset.execute(params![e.id, size, mtime])?;
            insert.execute(params![
                e.id,
                folder,
                e.name,
                nfc.normalize(&e.name),
                e.ext,
                e.kind,
                size,
                mtime,
                sidecar_mtime
            ])?;
        }
    }
    tx.commit()
}

/// Subfolders that no longer exist on disk. `try_exists` errors keep the rows.
fn drop_deleted_subfolders(
    index: &LibraryIndex,
    root: &Path,
    diff: &mut ScanDiff,
) -> Result<(), IndexError> {
    let mut prefix = normalize(root);
    if !prefix.ends_with(std::path::MAIN_SEPARATOR) {
        prefix.push(std::path::MAIN_SEPARATOR);
    }
    let folders: Vec<(String, String)> = index.read(move |c| {
        c.prepare("SELECT id, path FROM folders WHERE substr(path, 1, length(?1)) = ?1")?
            .query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    })?;
    for (id, path) in folders {
        if !matches!(Path::new(&path).try_exists(), Ok(false)) {
            continue;
        }
        let removed = index.write(move |c| {
            let tx = c.transaction()?;
            let ids = stamps(&tx, &id)?.into_keys().collect::<Vec<_>>();
            tx.execute("DELETE FROM folders WHERE id = ?1", [&id])?;
            tx.commit()?;
            Ok(ids)
        })?;
        diff.removed.extend(removed);
    }
    Ok(())
}
