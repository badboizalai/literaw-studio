//! Thumbnails of edited images (SPEC-U02 T-U02-16, REQ-U02-25): one background thread reads the
//! sidecar, keeps `images.edited` / `images.sidecar_hash` current, waits while a Develop session
//! interacts, renders through [`EditedRenderer`] and stores the result under the sidecar hash.
//!
//! shortcut: not mounted in `main.rs`; the P11 [`EditedRenderer`] needs the decoder and node graph
//! (T-P11-15). Mount it then and call `refresh` on session close, batch sync and folder scan.

use std::collections::{HashSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use literaw_io::library::{
    DEFAULT_CACHE_LIMIT_BYTES, IndexError, LibraryIndex, ThumbCache, ThumbKey, ThumbSizePx,
    ThumbSourceKind, ThumbWrite,
};
use literaw_io::sidecar::{MAX_SIDECAR_BYTES, SidecarDoc, load, sidecar_path};
use rusqlite::{OptionalExtension, params};
use tokio_util::sync::CancellationToken;

use crate::library::thumb_source::{GeneratedThumbs, ThumbOrigin, ThumbSourceError};
use crate::library::thumbs::compute_etag;
use crate::library::{
    ImageKind, LibChangeReason, LibChanged, LibThumbReady, LibrarySink, ThumbSize,
};
use crate::session::thumbnail::PriorityGate;

/// The P11 render of one image with its sidecar parameters.
pub trait EditedRenderer: Send + Sync + 'static {
    /// Oriented 256 and 1024 px JPEGs. A long render must yield to the [`PriorityGate`] between
    /// passes (`session::thumbnail::render_thumbnail` does).
    ///
    /// # Errors
    /// [`ThumbSourceError`] on decode or render failure, or cancellation.
    fn render(
        &self,
        path: &Path,
        kind: ImageKind,
        doc: &SidecarDoc,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError>;
}

#[derive(Default)]
struct Queue {
    order: VecDeque<String>,
    queued: HashSet<String>,
    busy: bool,
}

struct Ctx {
    index: Arc<LibraryIndex>,
    cache: ThumbCache,
    renderer: Arc<dyn EditedRenderer>,
    sink: Arc<dyn LibrarySink>,
    gate: Arc<PriorityGate>,
    queue: Mutex<Queue>,
    changed: Condvar,
    cancel: CancellationToken,
}

impl Ctx {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, ids: impl IntoIterator<Item = String>) {
        let mut q = self.queue();
        for id in ids {
            if q.queued.insert(id.clone()) {
                q.order.push_back(id);
            }
        }
        drop(q);
        self.changed.notify_all();
    }
}

/// The lowest priority thumbnail lane: at most one edited render at a time.
pub struct EditedThumbs {
    ctx: Arc<Ctx>,
    worker: Option<JoinHandle<()>>,
}

impl EditedThumbs {
    /// # Errors
    /// The worker thread cannot be spawned.
    pub fn new(
        index: Arc<LibraryIndex>,
        renderer: Arc<dyn EditedRenderer>,
        sink: Arc<dyn LibrarySink>,
        gate: Arc<PriorityGate>,
    ) -> io::Result<Self> {
        let ctx = Arc::new(Ctx {
            cache: ThumbCache::new(Arc::clone(&index), DEFAULT_CACHE_LIMIT_BYTES),
            index,
            renderer,
            sink,
            gate,
            queue: Mutex::default(),
            changed: Condvar::new(),
            cancel: CancellationToken::new(),
        });
        let shared = Arc::clone(&ctx);
        let worker = thread::Builder::new()
            .name("library-thumb-edited".to_owned())
            .spawn(move || worker_loop(&shared))?;
        Ok(Self {
            ctx,
            worker: Some(worker),
        })
    }

    /// The sidecar of `image_id` may have changed.
    pub fn refresh(&self, image_id: &str) {
        self.ctx.push([image_id.to_owned()]);
    }

    /// After a scan: checks every image of the folder that has, or had, an edit.
    pub fn refresh_folder(&self, folder_id: &str) {
        let folder = folder_id.to_owned();
        let ids = self.ctx.index.read(move |c| {
            c.prepare("SELECT id FROM images WHERE folder_id = ?1 AND (has_sidecar OR edited)")?
                .query_map([folder], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()
        });
        match ids {
            Ok(ids) => self.ctx.push(ids),
            Err(err) => tracing::warn!(error = %err, "failed to list edited images"),
        }
    }

    /// Waits up to `timeout` until nothing is queued or rendering.
    #[must_use]
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let (_queue, result) = self
            .ctx
            .changed
            .wait_timeout_while(self.ctx.queue(), timeout, |q| q.busy || !q.order.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        !result.timed_out()
    }
}

impl Drop for EditedThumbs {
    fn drop(&mut self) {
        {
            // Under the lock, so the worker cannot miss the wakeup.
            let _queue = self.ctx.queue();
            self.ctx.cancel.cancel();
        }
        self.ctx.changed.notify_all();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn worker_loop(ctx: &Ctx) {
    loop {
        let id = {
            let mut q = ctx
                .changed
                .wait_while(ctx.queue(), |q| {
                    q.order.is_empty() && !ctx.cancel.is_cancelled()
                })
                .unwrap_or_else(PoisonError::into_inner);
            if ctx.cancel.is_cancelled() {
                return;
            }
            let Some(id) = q.order.pop_front() else {
                continue;
            };
            // Removed before the work, so a change made during a render queues the image again.
            q.queued.remove(&id);
            q.busy = true;
            id
        };
        if let Err(err) = process(ctx, &id) {
            tracing::warn!(image_id = %id, error = %err, "edited thumbnail index access failed");
        }
        ctx.queue().busy = false;
        ctx.changed.notify_all();
    }
}

struct Row {
    path: PathBuf,
    folder_id: String,
    kind: ImageKind,
    src_size: i64,
    src_mtime: i64,
    edited: bool,
}

fn load_row(index: &LibraryIndex, image_id: &str) -> Result<Option<Row>, IndexError> {
    let id = image_id.to_owned();
    index.read(move |c| {
        c.query_row(
            "SELECT f.path, i.filename, i.kind, i.src_size, i.src_mtime, i.edited, i.folder_id
               FROM images i JOIN folders f ON f.id = i.folder_id
              WHERE i.id = ?1 AND i.crash_marked = 0",
            [id],
            |r| {
                Ok(Row {
                    path: PathBuf::from(r.get::<_, String>(0)?).join(r.get::<_, String>(1)?),
                    kind: match r.get::<_, String>(2)?.as_str() {
                        "jpeg" => ImageKind::Jpeg,
                        "tiff" => ImageKind::Tiff,
                        "png" => ImageKind::Png,
                        _ => ImageKind::Raw,
                    },
                    src_size: r.get(3)?,
                    src_mtime: r.get(4)?,
                    edited: r.get(5)?,
                    folder_id: r.get(6)?,
                })
            },
        )
        .optional()
    })
}

/// Sidecar hash and document. `None` when there is no readable sidecar next to the image.
///
/// shortcut: a sidecar redirected to the fallback directory (read-only folder) is not seen; use
/// `load_with_fallback` here once the app keeps that directory in one place.
fn read_sidecar(image: &Path) -> Option<([u8; 32], SidecarDoc)> {
    use std::io::Read as _;
    let path = sidecar_path(image);
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .ok()?
        .take(MAX_SIDECAR_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    // Hashed before the parse: a write in between leaves a stale hash, so it renders again.
    let hash = *blake3::hash(&bytes).as_bytes();
    // The source hash and size only raise a `SourceChanged` warning, which is not needed here.
    let loaded = load(&path, "", 0).ok()??;
    Some((hash, loaded.doc))
}

fn process(ctx: &Ctx, image_id: &str) -> Result<(), IndexError> {
    let Some(row) = load_row(&ctx.index, image_id)? else {
        return Ok(());
    };
    let sidecar = read_sidecar(&row.path);
    let edited = sidecar.as_ref().is_some_and(|(_, doc)| {
        doc.params
            .to_sparse_json(doc.source.kind)
            .as_object()
            .is_some_and(|changes| !changes.is_empty())
    });
    let hash = sidecar.as_ref().map(|(hash, _)| hash.to_vec());
    let id = image_id.to_owned();
    let stored = hash.clone();
    ctx.index.write(move |c| {
        c.execute(
            "UPDATE images SET edited = ?2, sidecar_hash = ?3 WHERE id = ?1",
            params![id, edited, stored],
        )
    })?;
    if edited != row.edited {
        ctx.sink.changed(LibChanged {
            folder_id: row.folder_id.clone(),
            reason: LibChangeReason::Edited,
            image_ids: vec![image_id.to_owned()],
        });
    }
    let (Some((hash, doc)), true) = (sidecar, edited) else {
        if row.edited {
            // The URL changes back, so the grid asks again and the embedded one is rebuilt.
            let etag = compute_etag(row.src_size, row.src_mtime, None, ThumbOrigin::Embedded);
            ready(ctx, image_id, &etag);
        }
        return Ok(());
    };

    let key = ThumbKey::edited(row.src_size, row.src_mtime, hash);
    let cached = |size| ctx.cache.has_valid(image_id, size, &key);
    if cached(ThumbSizePx::S256)?.is_some() && cached(ThumbSizePx::S1024)?.is_some() {
        return Ok(());
    }
    if ctx.gate.wait_idle(&ctx.cancel).is_err() {
        return Ok(());
    }
    let thumbs = match ctx.renderer.render(&row.path, row.kind, &doc, &ctx.cancel) {
        Ok(thumbs) => thumbs,
        Err(err) => {
            // The embedded picture still shows, so the image is not marked as broken.
            tracing::warn!(image_id = %image_id, error_code = err.error_code().as_str(),
                "edited thumbnail render failed");
            return Ok(());
        }
    };
    let writes = [
        (ThumbSizePx::S256, &thumbs.small),
        (ThumbSizePx::S1024, &thumbs.large),
    ]
    .map(|(size, thumb)| ThumbWrite {
        image_id,
        size,
        key: &key,
        source: ThumbSourceKind::Edited,
        width: thumb.width,
        height: thumb.height,
        jpeg: &thumb.jpeg,
    });
    ctx.cache.put_batch_with(&writes, |_| Ok(()))?;
    let etag = compute_etag(
        row.src_size,
        row.src_mtime,
        key.sidecar_hash.as_deref(),
        ThumbOrigin::Edited,
    );
    ready(ctx, image_id, &etag);
    Ok(())
}

fn ready(ctx: &Ctx, image_id: &str, etag: &str) {
    for size in [ThumbSize::S256, ThumbSize::S1024] {
        ctx.sink.thumb_ready(LibThumbReady {
            image_id: image_id.to_owned(),
            size,
            etag: etag.to_owned(),
        });
    }
}
