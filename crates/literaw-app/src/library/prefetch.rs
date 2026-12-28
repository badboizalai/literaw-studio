//! Loupe data (SPEC-U02 plan §2.6, REQ-U02-16, -17): the RAM cache of screen-size embedded
//! previews behind `lib_prefetch`, and the Info panel's view of one image's metadata.
//! `ImageMetaView` has no `Debug`: GPS, serials, artist and IPTC are personal data.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use literaw_core::memory::MemoryBudget;
use literaw_raw::meta::{ImageMeta, metadata};
use literaw_raw::{DecodeLimits, RawSource};
use serde::Serialize;
use specta::Type;
use tokio_util::sync::CancellationToken;

use super::thumb_source::{EncodedThumb, GeneratedThumbs, ThumbSource, ThumbSourceError};
use super::thumbs::ThumbnailService;
use super::{ImageKind, Library, invalid};
use crate::ipc::error::{ErrorCode, IpcError};

/// Long edge the loupe asks `literaw://preview` for; prefetch must use the same key.
pub const LOUPE_EDGE: u32 = 2560;
/// Two images ahead and one behind.
const MAX_PREFETCH: usize = 3;

/// Previews kept in RAM: 4 where P11 allows one session only (< 12 GiB), else 8.
#[must_use]
pub fn preview_capacity(budget: &MemoryBudget) -> usize {
    if budget.max_sessions > 1 { 8 } else { 4 }
}

type Stamp = (u64, Option<SystemTime>);

struct Entry {
    path: PathBuf,
    edge: u32,
    stamp: Stamp,
    image: EncodedThumb,
}

/// A [`ThumbSource`] that keeps the last previews (JPEG bytes), least recently used first.
pub struct PreviewCache {
    source: Arc<dyn ThumbSource>,
    capacity: usize,
    entries: Mutex<Vec<Entry>>,
}

impl PreviewCache {
    #[must_use]
    pub fn new(source: Arc<dyn ThumbSource>, capacity: usize) -> Self {
        Self {
            source,
            capacity: capacity.max(1),
            entries: Mutex::default(),
        }
    }
}

impl ThumbSource for PreviewCache {
    fn generate(
        &self,
        path: &Path,
        expected_kind: ImageKind,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        self.source.generate(path, expected_kind, cancel)
    }

    // shortcut: two concurrent misses of one image both decode; join them if the perf run shows it.
    fn preview(
        &self,
        path: &Path,
        expected_kind: ImageKind,
        edge: u32,
        cancel: &CancellationToken,
    ) -> Result<EncodedThumb, ThumbSourceError> {
        let stamp: Stamp = std::fs::metadata(path)
            .map(|m| (m.len(), m.modified().ok()))
            .map_err(|e| ThumbSourceError::Io(e.kind()))?;
        let same = |e: &Entry| e.path == path && e.edge == edge;
        {
            let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(at) = entries.iter().position(same) {
                let entry = entries.remove(at);
                if entry.stamp == stamp {
                    let image = entry.image.clone();
                    entries.push(entry);
                    return Ok(image);
                }
            }
        }
        let image = self.source.preview(path, expected_kind, edge, cancel)?;
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries.retain(|e| !same(e));
        if entries.len() >= self.capacity {
            entries.remove(0);
        }
        entries.push(Entry {
            path: path.to_owned(),
            edge,
            stamp,
            image: image.clone(),
        });
        Ok(image)
    }

    fn restart_count(&self) -> u64 {
        self.source.restart_count()
    }
}

/// Runs `lib_prefetch`; a newer call stops the older one, so held arrow keys do not pile up work.
#[derive(Default)]
pub struct Prefetcher {
    latest: AtomicU64,
}

impl Prefetcher {
    /// Claims the next run; call on arrival, before queueing [`Self::run`].
    pub fn claim(&self) -> u64 {
        self.latest.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Fills the preview cache for `image_ids`, in order. Unknown or broken images are skipped.
    /// Blocks on the decoder.
    ///
    /// # Errors
    /// `E_INVALID_ARG` for more than three ids.
    pub fn run(
        &self,
        run: u64,
        service: &ThumbnailService,
        image_ids: &[String],
    ) -> Result<(), IpcError> {
        if image_ids.len() > MAX_PREFETCH {
            return Err(invalid("too_many_ids"));
        }
        for id in image_ids {
            if self.latest.load(Ordering::SeqCst) != run {
                break;
            }
            let _ = service.preview(id, LOUPE_EDGE);
        }
        Ok(())
    }
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GpsView {
    pub lat: f64,
    pub lon: f64,
    pub alt_m: Option<f64>,
}

/// One image for the Info panel (`lib_get_metadata`). `gps` and the serials are `None` unless
/// the user asked for the location.
#[derive(Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImageMetaView {
    pub filename: String,
    /// `f64` is exact up to 2^53 (REQ-F04-06).
    pub size_bytes: Option<f64>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens_make: Option<String>,
    pub lens_model: Option<String>,
    pub min_focal_mm: Option<f32>,
    pub max_focal_mm: Option<f32>,
    pub iso: Option<u32>,
    pub shutter_num: Option<u32>,
    pub shutter_den: Option<u32>,
    pub f_number: Option<f32>,
    pub focal_mm: Option<f32>,
    pub focal_35mm: Option<u32>,
    pub bias_ev: Option<f32>,
    pub metering: Option<String>,
    pub flash_fired: Option<bool>,
    pub wb_mode: Option<String>,
    /// Camera wall-clock time, `YYYY-MM-DDTHH:MM:SS`.
    pub captured_at: Option<String>,
    pub tz_offset: Option<String>,
    /// As displayed (after orientation).
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub orientation: Option<u8>,
    pub artist: Option<String>,
    pub copyright: Option<String>,
    pub iptc_caption: Option<String>,
    pub iptc_keywords: Vec<String>,
    pub iptc_location: Option<String>,
    pub rating: u8,
    pub label: Option<String>,
    pub fuji_dr: Option<u16>,
    pub fuji_film_sim: Option<String>,
    pub gps: Option<GpsView>,
    pub body_serial: Option<String>,
    pub lens_serial: Option<String>,
}

fn text(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

fn apply_meta(view: &mut ImageMetaView, meta: ImageMeta, include_location: bool) {
    view.make = text(meta.make);
    view.model = text(meta.model);
    if let Some(lens) = meta.lens {
        view.lens_make = lens.make;
        view.lens_model = lens.model;
        view.min_focal_mm = lens.min_focal_mm;
        view.max_focal_mm = lens.max_focal_mm;
    }
    let e = meta.exposure;
    view.iso = e.iso;
    view.shutter_num = e.shutter.map(|s| s.num);
    view.shutter_den = e.shutter.map(|s| s.den);
    view.f_number = e.f_number;
    view.focal_mm = e.focal_mm;
    view.focal_35mm = e.focal_35mm;
    view.bias_ev = e.bias_ev;
    view.metering = e.metering.map(str::to_owned);
    view.flash_fired = e.flash_fired;
    view.wb_mode = e.wb_mode.map(str::to_owned);
    if let Some(time) = meta.captured_at {
        view.captured_at = Some(time.local);
        view.tz_offset = time.offset;
    }
    let (w, h) = (meta.dims.width, meta.dims.height);
    // EXIF 5..=8 are the quarter turns.
    let (w, h) = if meta.orientation >= 5 {
        (h, w)
    } else {
        (w, h)
    };
    view.width = Some(w);
    view.height = Some(h);
    view.orientation = Some(meta.orientation);
    view.artist = meta.artist;
    view.copyright = meta.copyright;
    if let Some(iptc) = meta.iptc {
        view.iptc_caption = iptc.caption;
        view.iptc_keywords = iptc.keywords;
        let place: Vec<String> = [iptc.city, iptc.country].into_iter().flatten().collect();
        view.iptc_location = text(place.join(", "));
    }
    if let Some(fuji) = meta.fuji {
        view.fuji_dr = fuji.dynamic_range;
        view.fuji_film_sim = fuji.film_simulation.map(str::to_owned);
    }
    if include_location {
        view.gps = meta.gps.map(|g| GpsView {
            lat: g.lat,
            lon: g.lon,
            alt_m: g.alt_m,
        });
        if let Some(serials) = meta.serials {
            view.body_serial = serials.body;
            view.lens_serial = serials.lens;
        }
    }
}

impl Library {
    /// Info panel data. A file without readable RAW metadata still gets its file fields.
    /// Blocks on the disk.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown id; `E_INVALID_ARG` / `E_UNKNOWN` as for the index.
    pub fn image_metadata(
        &self,
        image_id: &str,
        include_location: bool,
    ) -> Result<ImageMetaView, IpcError> {
        let image = self.batch_image(image_id)?;
        let summary = self.summaries(&[image_id.to_owned()])?.pop();
        let size = std::fs::metadata(&image.path)
            .map_err(|_| IpcError::new(ErrorCode::NotFound).with_param("what", "image"))?
            .len();
        let (width, height) = image.dimensions.unzip();
        #[allow(clippy::cast_precision_loss)] // file sizes are far below 2^53.
        let mut view = ImageMetaView {
            filename: image.filename,
            size_bytes: Some(size as f64),
            width,
            height,
            orientation: image.orientation,
            ..ImageMetaView::default()
        };
        if let Some(summary) = summary {
            view.rating = summary.rating;
            view.label = summary
                .label
                .and_then(|l| serde_json::to_value(l).ok())
                .and_then(|v| v.as_str().map(str::to_owned));
        }
        // shortcut: LibRaw reads RAW only, so JPEG/TIFF/PNG show file fields; add an EXIF-only
        // reader to literaw-raw when the panel needs camera fields for them.
        if image.raw {
            let limits = DecodeLimits::default();
            let meta = RawSource::open(&image.path, &limits, &CancellationToken::new())
                .and_then(|src| metadata(&src, &limits, include_location));
            match meta {
                Ok(meta) => apply_meta(&mut view, meta, include_location),
                Err(error) => tracing::warn!(%error, "no RAW metadata for the info panel"),
            }
        }
        Ok(view)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::atomic::AtomicUsize;

    use literaw_raw::FileKind;
    use literaw_raw::meta::{Dims, ExposureInfo, GpsInfo, Serials};

    use super::*;

    #[derive(Default)]
    struct Counting(AtomicUsize);

    impl ThumbSource for Counting {
        fn generate(
            &self,
            _: &Path,
            _: ImageKind,
            _: &CancellationToken,
        ) -> Result<GeneratedThumbs, ThumbSourceError> {
            Err(ThumbSourceError::Cancelled)
        }

        fn preview(
            &self,
            _: &Path,
            _: ImageKind,
            _: u32,
            _: &CancellationToken,
        ) -> Result<EncodedThumb, ThumbSourceError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(EncodedThumb {
                jpeg: vec![1],
                width: 1,
                height: 1,
            })
        }
    }

    // TC-PERF-LIB-005 (cache part): a prefetched preview is served without decoding again.
    #[test]
    fn preview_cache_hits_evicts_lru_and_sees_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, name).unwrap();
            path
        };
        let (a, b, c) = (file("a"), file("b"), file("c"));
        let source = Arc::new(Counting::default());
        let cache = PreviewCache::new(source.clone(), 2);
        let decodes = |path: &Path| {
            cache
                .preview(path, ImageKind::Raw, LOUPE_EDGE, &CancellationToken::new())
                .unwrap();
            source.0.load(Ordering::SeqCst)
        };
        assert_eq!(decodes(&a), 1);
        assert_eq!(decodes(&b), 2);
        assert_eq!(decodes(&a), 2, "cached");
        assert_eq!(decodes(&c), 3, "evicts b, the least recently used");
        assert_eq!(decodes(&a), 3);
        assert_eq!(decodes(&b), 4);
        std::fs::write(&a, "changed").unwrap();
        assert_eq!(decodes(&a), 5, "stale entry");
    }

    // TC-UNIT-LIB-008: GPS and serials leave the host only on request.
    #[test]
    fn location_and_serials_need_the_request() {
        let meta = || ImageMeta {
            format: FileKind::TiffBasedRaw,
            make: "Sony".into(),
            model: String::new(),
            lens: None,
            exposure: ExposureInfo::default(),
            captured_at: None,
            gps: Some(GpsInfo {
                lat: 10.5,
                lon: 106.7,
                alt_m: None,
            }),
            dims: Dims {
                raw_width: 6048,
                raw_height: 4024,
                width: 6000,
                height: 4000,
            },
            orientation: 6,
            artist: None,
            copyright: None,
            iptc: None,
            rating: None,
            label: None,
            fuji: None,
            serials: Some(Serials {
                body: Some("B1".into()),
                lens: None,
            }),
        };
        let mut view = ImageMetaView::default();
        apply_meta(&mut view, meta(), false);
        assert!(view.gps.is_none() && view.body_serial.is_none());
        assert_eq!(
            (view.make.as_deref(), view.model.as_deref()),
            (Some("Sony"), None)
        );
        assert_eq!((view.width, view.height), (Some(4000), Some(6000)));

        apply_meta(&mut view, meta(), true);
        assert!((view.gps.unwrap().lat - 10.5).abs() < f64::EPSILON);
        assert_eq!(view.body_serial.as_deref(), Some("B1"));
    }
}
