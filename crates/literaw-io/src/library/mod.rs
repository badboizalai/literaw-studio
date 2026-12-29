//! Library cache (SPEC-U02): `index.db` holds nothing that sidecars cannot rebuild.

mod filter;
mod fsops;
mod index;
mod migrate;
mod offline;
mod path_norm;
mod scan;
mod thumb_cache;
mod watch;
mod xmp_meta;

pub use filter::{
    ColorLabel, Flag, ImageKind, ImageRow, LibFilter, LibSort, SortBy, list_images, query_images,
};

pub use fsops::{
    FsOpError, TrashReceipt, image_bundle, move_image, rename_image, restore_trashed, trash_images,
};
pub use index::{IndexError, IndexMoveGuard, LibraryIndex};
pub use migrate::SCHEMA_VERSION;
pub use offline::{MetaEdit, OfflineQueue, OfflineReason, probe};
pub use path_norm::{folder_id, image_id, normalize};
pub use scan::{Scan, ScanDiff, ScanError, kind_of, scan_folder};
pub use thumb_cache::{
    CacheInfo, CachedThumbRow, DEFAULT_CACHE_LIMIT_BYTES, EvictReport, KV_CACHE_BYTES, ThumbCache,
    ThumbKey, ThumbSizePx, ThumbSourceKind, ThumbWrite, cache_info, clear_thumbs, evict_lru,
    get_thumb, has_valid_thumb, put_thumb, put_thumbs_batch,
};
pub use watch::{FolderWatcher, WatchError, watch_folder};
pub use xmp_meta::{XmpMeta, XmpMetaError, parse_xmp, read_xmp_meta};
