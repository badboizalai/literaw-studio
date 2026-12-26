//! ThumbnailService tests (SPEC-U02 T-U02-05):
//! TC-UNIT-LIB-003, TC-INT-LIB-001, TC-INT-LIB-002, TC-INT-LIB-006, TC-PERF-LIB-002.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::too_many_lines)]

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use literaw_app::ipc::error::ErrorCode;
use literaw_app::library::queue::{EnqueueOutcome, ThumbPriority, ThumbQueue, ThumbRequest};
use literaw_app::library::thumb_source::{
    DecoderProcessConfig, EncodedThumb, GeneratedThumbs, HalfSizeFallback, ProcessThumbSource,
    ThumbOrigin, ThumbSource, ThumbSourceError, decode_and_build_thumbs,
    run_decoder_worker_stdio_with_hook,
};
use literaw_app::library::thumbs::{ThumbServiceConfig, ThumbnailService};
use literaw_app::library::{
    ImageKind, LibChanged, LibScanProgress, LibThumbReady, LibrarySink, ThumbSize,
};
use literaw_io::library::{LibraryIndex, folder_id, image_id, scan_folder};
use literaw_raw::orientation::Transform;
use rusqlite::params;
use tokio_util::sync::CancellationToken;
use turbojpeg::{Compressor, Decompressor, PixelFormat, Subsamp};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct ThumbRecorder {
    ready: Mutex<Vec<LibThumbReady>>,
}

impl LibrarySink for ThumbRecorder {
    fn scan_progress(&self, _event: LibScanProgress) {}
    fn changed(&self, _event: LibChanged) {}
    fn thumb_ready(&self, event: LibThumbReady) {
        lock(&self.ready).push(event);
    }
}

/// Builds a 4-quadrant RGB image with distinct corner colors:
/// TL = red, TR = green, BL = blue, BR = yellow.
fn quadrant_rgb(w: u32, h: u32) -> Vec<u8> {
    let mut rgb = vec![0u8; w as usize * h as usize * 3];
    for y in 0..h {
        for x in 0..w {
            let color = match (x < w / 2, y < h / 2) {
                (true, true) => [240, 20, 20],    // TL: red
                (false, true) => [20, 240, 20],   // TR: green
                (true, false) => [20, 20, 240],   // BL: blue
                (false, false) => [240, 240, 20], // BR: yellow
            };
            let idx = (y as usize * w as usize + x as usize) * 3;
            rgb[idx..idx + 3].copy_from_slice(&color);
        }
    }
    rgb
}

/// Inverse-orients an upright RGB buffer so applying EXIF `orientation` restores `upright`.
fn inverse_orient(upright: &[u8], w: u32, h: u32, exif: u8) -> (Vec<u8>, u32, u32) {
    let t = Transform::from_exif(exif).expect("valid exif 1..=8");
    let (stored_w, stored_h) = if t.transpose { (h, w) } else { (w, h) };
    let mut stored = vec![0u8; stored_w as usize * stored_h as usize * 3];
    for r in 0..stored_h as usize {
        for c in 0..stored_w as usize {
            let (ur, uc) = t.map(stored_h as usize, stored_w as usize, r, c);
            let src_idx = (ur * w as usize + uc) * 3;
            let dst_idx = (r * stored_w as usize + c) * 3;
            stored[dst_idx..dst_idx + 3].copy_from_slice(&upright[src_idx..src_idx + 3]);
        }
    }
    (stored, stored_w, stored_h)
}

fn encode_jpeg(rgb: &[u8], w: u32, h: u32, quality: i32) -> Vec<u8> {
    let mut c = Compressor::new().expect("compressor");
    c.set_quality(quality).expect("quality");
    c.set_subsamp(Subsamp::Sub2x2).expect("subsamp");
    c.compress_to_vec(turbojpeg::Image {
        pixels: rgb,
        width: w as usize,
        pitch: w as usize * 3,
        height: h as usize,
        format: PixelFormat::RGB,
    })
    .expect("compress")
}

/// Inserts a minimal APP1 EXIF orientation segment right after the JPEG SOI marker.
fn inject_exif_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    let mut exif = Vec::new();
    exif.extend_from_slice(b"Exif\0\0");
    // Little-endian TIFF header + IFD0 with 1 entry (Tag 0x0112 = Orientation).
    exif.extend_from_slice(b"II");
    exif.extend_from_slice(&42u16.to_le_bytes());
    exif.extend_from_slice(&8u32.to_le_bytes());
    exif.extend_from_slice(&1u16.to_le_bytes());
    exif.extend_from_slice(&0x0112u16.to_le_bytes());
    exif.extend_from_slice(&3u16.to_le_bytes()); // SHORT
    exif.extend_from_slice(&1u32.to_le_bytes());
    exif.extend_from_slice(&orientation.to_le_bytes());
    exif.extend_from_slice(&0u16.to_le_bytes());
    exif.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0

    let seg_len = u16::try_from(exif.len() + 2).expect("len");
    let mut out = Vec::with_capacity(jpeg.len() + exif.len() + 4);
    out.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE1]);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// Minimal synthetic DNG containing an optional embedded JPEG preview (same TIFF structure as
/// `literaw-raw/tests/common/mod.rs`).
fn make_dng(orientation: u16, preview: Option<(u16, u16, &[u8])>) -> Vec<u8> {
    type Entry = (u16, u16, u32, Vec<u8>);
    let short = |tag: u16, v: u16| -> Entry { (tag, 3, 1, v.to_le_bytes().to_vec()) };
    let long = |tag: u16, v: u32| -> Entry { (tag, 4, 1, v.to_le_bytes().to_vec()) };
    let push_ifd = |out: &mut Vec<u8>, mut entries: Vec<Entry>, data: &[u8], last: bool| {
        let extra_off = out.len() + 2 + entries.len() * 12 + 4;
        let mut extra = Vec::new();
        for e in &mut entries {
            if e.3.len() > 4 {
                let off = u32::try_from(extra_off + extra.len()).expect("off");
                extra.extend_from_slice(&e.3);
                e.3 = off.to_le_bytes().to_vec();
            }
        }
        let data_off = extra_off + extra.len();
        let next = if last { 0 } else { data_off + data.len() };
        out.extend_from_slice(&u16::try_from(entries.len()).expect("cnt").to_le_bytes());
        for (tag, ty, count, mut val) in entries {
            if tag == 273 {
                val = u32::try_from(data_off).expect("off").to_le_bytes().to_vec();
            }
            val.resize(4, 0);
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&val);
        }
        out.extend_from_slice(&u32::try_from(next).expect("next").to_le_bytes());
        out.extend_from_slice(&extra);
        out.extend_from_slice(data);
    };

    let (w, h) = (64u32, 48u32);
    let raw: Vec<u8> = (0..w * h)
        .flat_map(|i| u16::try_from(i % 4096).expect("px").to_le_bytes())
        .collect();
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    let mut ifd0 = vec![
        long(254, 0),
        long(256, w),
        long(257, h),
        short(258, 16),
        short(259, 1),
        short(262, 32803),
        (271, 2, 8, b"Literaw\0".to_vec()),
        (272, 2, 10, b"Synthetic\0".to_vec()),
        long(273, 0),
        short(274, orientation),
        short(277, 1),
        long(278, h),
        long(279, w * h * 2),
        short(284, 1),
        (33421, 3, 2, vec![2, 0, 2, 0]),
        (33422, 1, 4, vec![0, 1, 1, 2]),
        (50706, 1, 4, vec![1, 4, 0, 0]),
        (50708, 2, 18, b"Literaw Synthetic\0".to_vec()),
    ];
    ifd0.sort_by_key(|e| e.0);
    push_ifd(&mut out, ifd0, &raw, preview.is_none());
    if let Some((pw, ph, bytes)) = preview {
        push_ifd(
            &mut out,
            vec![
                long(254, 1),
                long(256, u32::from(pw)),
                long(257, u32::from(ph)),
                (258, 3, 3, vec![8, 0, 8, 0, 8, 0]),
                short(259, 7),
                short(262, 6),
                long(273, 0),
                short(277, 3),
                long(278, u32::from(ph)),
                long(279, u32::try_from(bytes.len()).expect("len")),
            ],
            bytes,
            true,
        );
    }
    out
}

/// Minimal uncompressed RGB8 TIFF with EXIF orientation tag 274.
fn make_tiff(rgb: &[u8], w: u32, h: u32, orientation: u16) -> Vec<u8> {
    type Entry = (u16, u16, u32, Vec<u8>);
    let short = |tag: u16, v: u16| -> Entry { (tag, 3, 1, v.to_le_bytes().to_vec()) };
    let long = |tag: u16, v: u32| -> Entry { (tag, 4, 1, v.to_le_bytes().to_vec()) };
    let mut entries = vec![
        long(256, w),
        long(257, h),
        (258, 3, 3, vec![8, 0, 8, 0, 8, 0]),
        short(259, 1), // uncompressed
        short(262, 2), // RGB
        long(273, 0),
        short(274, orientation),
        short(277, 3),
        long(278, h),
        long(279, u32::try_from(rgb.len()).expect("len")),
        short(284, 1),
    ];
    entries.sort_by_key(|e| e.0);
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    let extra_off = out.len() + 2 + entries.len() * 12 + 4;
    let mut extra = Vec::new();
    for e in &mut entries {
        if e.3.len() > 4 {
            let off = u32::try_from(extra_off + extra.len()).expect("off");
            extra.extend_from_slice(&e.3);
            e.3 = off.to_le_bytes().to_vec();
        }
    }
    let data_off = extra_off + extra.len();
    out.extend_from_slice(&u16::try_from(entries.len()).expect("cnt").to_le_bytes());
    for (tag, ty, count, mut val) in entries {
        if tag == 273 {
            val = u32::try_from(data_off).expect("off").to_le_bytes().to_vec();
        }
        val.resize(4, 0);
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&val);
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&extra);
    out.extend_from_slice(rgb);
    out
}

fn make_png(rgb: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    writer.write_image_data(rgb).expect("png data");
    drop(writer);
    out
}

fn assert_quadrant_corners(jpeg: &[u8], expected_w: u32, expected_h: u32, label: &str) {
    let mut dec = Decompressor::new().expect("decompressor");
    let hdr = dec.read_header(jpeg).expect("jpeg header");
    assert_eq!(
        (
            u32::try_from(hdr.width).expect("w"),
            u32::try_from(hdr.height).expect("h")
        ),
        (expected_w, expected_h),
        "dimensions mismatch for {label}"
    );
    let mut px = vec![0u8; hdr.width * hdr.height * 3];
    dec.decompress(
        jpeg,
        turbojpeg::Image {
            pixels: &mut px[..],
            width: hdr.width,
            pitch: hdr.width * 3,
            height: hdr.height,
            format: PixelFormat::RGB,
        },
    )
    .expect("decompress");

    let sample = |x: usize, y: usize| -> [u8; 3] {
        let i = (y * hdr.width + x) * 3;
        [px[i], px[i + 1], px[i + 2]]
    };
    let (qw, qh) = (hdr.width / 4, hdr.height / 4);
    let tl = sample(qw, qh);
    let tr = sample(hdr.width - 1 - qw, qh);
    let bl = sample(qw, hdr.height - 1 - qh);
    let br = sample(hdr.width - 1 - qw, hdr.height - 1 - qh);

    assert!(
        tl[0] > 180 && tl[1] < 80 && tl[2] < 80,
        "{label} TL expected red, got {tl:?}"
    );
    assert!(
        tr[1] > 180 && tr[0] < 80 && tr[2] < 80,
        "{label} TR expected green, got {tr:?}"
    );
    assert!(
        bl[2] > 180 && bl[0] < 80 && bl[1] < 80,
        "{label} BL expected blue, got {bl:?}"
    );
    assert!(
        br[0] > 180 && br[1] > 180 && br[2] < 80,
        "{label} BR expected yellow, got {br:?}"
    );
}

fn has_exif_segment(jpeg: &[u8]) -> bool {
    jpeg.windows(8)
        .any(|w| w[0] == 0xFF && w[1] == 0xE1 && &w[4..8] == b"Exif")
}

// TC-UNIT-LIB-003: 4 priority levels, (imageId, size) dedupe/promotion, and folder cancel.
#[test]
fn tc_unit_lib_003_priority_order_dedupe_and_cancel() {
    let queue = ThumbQueue::new();

    // Enqueue 4 priority levels out of order.
    let req =
        |id: &str, folder: &str, size: ThumbSize, priority: ThumbPriority, idx: Option<usize>| {
            ThumbRequest {
                image_id: id.to_owned(),
                folder_id: folder.to_owned(),
                size,
                priority,
                index: idx,
            }
        };

    assert_eq!(
        queue.enqueue(req(
            "i_edited",
            "f1",
            ThumbSize::S256,
            ThumbPriority::Edited,
            None
        )),
        EnqueueOutcome::Enqueued
    );
    assert_eq!(
        queue.enqueue(req(
            "i_bg",
            "f1",
            ThumbSize::S256,
            ThumbPriority::Background,
            Some(50)
        )),
        EnqueueOutcome::Enqueued
    );
    assert_eq!(
        queue.enqueue(req(
            "i_near",
            "f1",
            ThumbSize::S256,
            ThumbPriority::Near,
            Some(10)
        )),
        EnqueueOutcome::Enqueued
    );
    assert_eq!(
        queue.enqueue(req(
            "i_vis",
            "f1",
            ThumbSize::S256,
            ThumbPriority::Visible,
            Some(1)
        )),
        EnqueueOutcome::Enqueued
    );

    // Dedupe same (imageId, size): lower priority ignored, higher priority promotes.
    assert_eq!(
        queue.enqueue(req(
            "i_bg",
            "f1",
            ThumbSize::S256,
            ThumbPriority::Edited,
            Some(50)
        )),
        EnqueueOutcome::Deduplicated
    );
    // Different size is distinct.
    assert_eq!(
        queue.enqueue(req(
            "i_bg",
            "f1",
            ThumbSize::S1024,
            ThumbPriority::Background,
            Some(50)
        )),
        EnqueueOutcome::Enqueued
    );
    // Promote i_edited to Visible.
    assert_eq!(
        queue.enqueue(req(
            "i_edited",
            "f1",
            ThumbSize::S256,
            ThumbPriority::Visible,
            Some(2)
        )),
        EnqueueOutcome::Promoted
    );

    let mut order = Vec::new();
    while let Some(job) = queue.try_pop() {
        order.push((job.key.image_id.clone(), job.key.size, job.priority));
        queue.finish(&job.key);
    }
    assert_eq!(
        order,
        vec![
            ("i_vis".into(), ThumbSize::S256, ThumbPriority::Visible),
            ("i_edited".into(), ThumbSize::S256, ThumbPriority::Visible),
            ("i_near".into(), ThumbSize::S256, ThumbPriority::Near),
            ("i_bg".into(), ThumbSize::S256, ThumbPriority::Background),
            ("i_bg".into(), ThumbSize::S1024, ThumbPriority::Background),
        ]
    );

    // Folder cancellation removes pending jobs for f1 and cancels its token without touching f2.
    queue.enqueue(req(
        "a1",
        "f1",
        ThumbSize::S256,
        ThumbPriority::Visible,
        Some(0),
    ));
    queue.enqueue(req(
        "a2",
        "f1",
        ThumbSize::S256,
        ThumbPriority::Background,
        Some(1),
    ));
    queue.enqueue(req(
        "b1",
        "f2",
        ThumbSize::S256,
        ThumbPriority::Background,
        Some(0),
    ));
    let tok_f1 = queue.token_for_folder("f1");
    let tok_f2 = queue.token_for_folder("f2");
    assert_eq!(queue.cancel_folder("f1"), 2);
    assert!(tok_f1.is_cancelled());
    assert!(!tok_f2.is_cancelled());
    let next = queue.try_pop().expect("f2 item remains");
    assert_eq!(next.key.image_id, "b1");
    queue.finish(&next.key);
    assert!(queue.try_pop().is_none());
}

// TC-UNIT-LIB-003: viewport update promotes new visible/near tiles ahead of stale tiles.
#[test]
fn tc_unit_lib_003_viewport_reprioritizes_queue() {
    let queue = ThumbQueue::new();
    for i in 0..300 {
        let prio = if i < 20 {
            ThumbPriority::Visible
        } else if i < 60 {
            ThumbPriority::Near
        } else {
            ThumbPriority::Background
        };
        queue.enqueue(ThumbRequest {
            image_id: format!("i{i:04}"),
            folder_id: "f1".into(),
            size: ThumbSize::S256,
            priority: prio,
            index: Some(i),
        });
    }
    queue.update_viewport("f1", 280, 299, 20);
    let mut popped = Vec::new();
    for _ in 0..20 {
        let job = queue.try_pop().expect("job");
        popped.push((job.key.image_id.clone(), job.priority));
        queue.finish(&job.key);
    }
    for (id, prio) in &popped {
        assert_eq!(*prio, ThumbPriority::Visible);
        let idx: usize = id[1..].parse().expect("idx");
        assert!((280..=299).contains(&idx), "expected 280..=299, got {idx}");
    }
    // Next popped should be Near (240..280), not stale 0..20.
    let near = queue.try_pop().expect("near");
    assert_eq!(near.priority, ThumbPriority::Near);
    let idx: usize = near.key.image_id[1..].parse().expect("idx");
    assert!((240..280).contains(&idx), "expected near band, got {idx}");
    queue.finish(&near.key);
}

/// Deterministic slow fake source for TC-INT-LIB-001 (fast scroll & folder switch timing).
struct DelayedFakeSource {
    delay: Duration,
    tiny_jpeg: Vec<u8>,
    started: Mutex<Vec<(String, Instant)>>,
}

impl DelayedFakeSource {
    fn new(delay: Duration) -> Self {
        let rgb = vec![128u8; 16 * 16 * 3];
        let tiny_jpeg = encode_jpeg(&rgb, 16, 16, 85);
        Self {
            delay,
            tiny_jpeg,
            started: Mutex::new(Vec::new()),
        }
    }
}

impl ThumbSource for DelayedFakeSource {
    fn generate(
        &self,
        path: &Path,
        _expected_kind: ImageKind,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        if cancel.is_cancelled() {
            return Err(ThumbSourceError::Cancelled);
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
        lock(&self.started).push((stem, Instant::now()));
        let end = Instant::now() + self.delay;
        while Instant::now() < end {
            if cancel.is_cancelled() {
                return Err(ThumbSourceError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(GeneratedThumbs {
            small: EncodedThumb {
                jpeg: self.tiny_jpeg.clone(),
                width: 16,
                height: 16,
            },
            large: EncodedThumb {
                jpeg: self.tiny_jpeg.clone(),
                width: 16,
                height: 16,
            },
            source_width: 16,
            source_height: 16,
            orientation: 1,
            origin: ThumbOrigin::Embedded,
        })
    }
}

// TC-INT-LIB-001: 2,000-image folder, 1,500+ queued, rapid scroll to end prioritizes visible
// tiles; switching folder cancels old jobs within 200 ms.
#[test]
fn tc_int_lib_001_rapid_scroll_2000_and_folder_switch_cancel() {
    let tmp = tempfile::tempdir().expect("tmp");
    let dir_a = tmp.path().join("folder_a");
    let dir_b = tmp.path().join("folder_b");
    fs::create_dir_all(&dir_a).expect("dir a");
    fs::create_dir_all(&dir_b).expect("dir b");

    let index = Arc::new(LibraryIndex::open(tmp.path().join("index.db")).expect("db"));
    let fid_a = folder_id(&dir_a);
    let fid_b = folder_id(&dir_b);

    // Seed 2,000 image rows directly in index.db for speed (no need to create 2,000 disk files
    // since DelayedFakeSource does not read disk).
    let ids_a: Vec<String> = (0..2000)
        .map(|i| image_id(&dir_a.join(format!("IMG_{i:04}.jpg"))))
        .collect();
    let ids_b: Vec<String> = (0..20)
        .map(|i| image_id(&dir_b.join(format!("NEW_{i:04}.jpg"))))
        .collect();
    {
        let first_dir = dir_a.to_string_lossy().into_owned();
        let second_dir = dir_b.to_string_lossy().into_owned();
        let first_fid = fid_a.clone();
        let second_fid = fid_b.clone();
        let first_ids = ids_a.clone();
        let second_ids = ids_b.clone();
        index
            .write(move |c| {
                let tx = c.transaction()?;
                tx.execute(
                    "INSERT INTO folders (id, path, image_count) VALUES (?1, ?2, 2000)",
                    params![first_fid, first_dir],
                )?;
                tx.execute(
                    "INSERT INTO folders (id, path, image_count) VALUES (?1, ?2, 20)",
                    params![second_fid, second_dir],
                )?;
                {
                    let mut stmt = tx.prepare(
                        "INSERT INTO images (id, folder_id, filename, filename_nfc, ext, kind, src_size, src_mtime)
                         VALUES (?1, ?2, ?3, ?3, 'jpg', 'jpeg', 100, 1000)",
                    )?;
                    for (i, id) in first_ids.iter().enumerate() {
                        let name = format!("IMG_{i:04}.jpg");
                        stmt.execute(params![id, first_fid, name])?;
                    }
                    for (i, id) in second_ids.iter().enumerate() {
                        let name = format!("NEW_{i:04}.jpg");
                        stmt.execute(params![id, second_fid, name])?;
                    }
                }
                tx.commit()
            })
            .expect("seed db");
    }

    let source = Arc::new(DelayedFakeSource::new(Duration::from_millis(4)));
    let sink = Arc::new(ThumbRecorder::default());
    let svc = ThumbnailService::new(
        Arc::clone(&index),
        source.clone(),
        sink.clone(),
        ThumbServiceConfig {
            workers: 2,
            screen_tiles: 50,
        },
    );

    let pairs_a: Vec<(String, usize)> = ids_a
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    svc.enqueue_folder(&fid_a, &pairs_a, ThumbSize::S256, 0, 49);
    // Scroll quickly to the end (1950..=1999) while >1,500 jobs are queued.
    svc.set_viewport(&fid_a, 1950, 1999);

    let target_set: HashSet<String> = ids_a[1950..2000].iter().cloned().collect();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let done_targets = lock(&sink.ready)
            .iter()
            .filter(|e| e.size == ThumbSize::S256 && target_set.contains(&e.image_id))
            .map(|e| e.image_id.clone())
            .collect::<HashSet<_>>()
            .len();
        if done_targets == 50 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for visible tail ({done_targets}/50)"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    // All 50 end-of-folder visible tiles must finish long before the 1,500+ middle background tiles.
    let completed_256: Vec<String> = lock(&sink.ready)
        .iter()
        .filter(|e| e.size == ThumbSize::S256)
        .map(|e| e.image_id.clone())
        .collect();
    assert!(
        completed_256.len() < 300,
        "expected visible tail to run ahead of backlog, but {} jobs ran before tail finished",
        completed_256.len()
    );

    // Now switch to folder B; folder A jobs must stop within 200 ms (REQ-U02-04).
    let switched_at = Instant::now();
    svc.switch_folder(&fid_b);
    let pairs_b: Vec<(String, usize)> = ids_b
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    svc.enqueue_folder(&fid_b, &pairs_b, ThumbSize::S256, 0, 19);

    assert!(
        svc.wait_idle(Duration::from_secs(5)),
        "folder B did not finish"
    );
    let cutoff = switched_at + Duration::from_millis(200);
    let late_a: Vec<_> = lock(&source.started)
        .iter()
        .filter(|(stem, at)| stem.starts_with("IMG_") && *at > cutoff)
        .cloned()
        .collect();
    assert!(
        late_a.is_empty(),
        "folder A jobs still started > 200 ms after switch: {late_a:?}"
    );
}

struct MockHalfSizeFallback {
    calls: AtomicUsize,
}

impl HalfSizeFallback for MockHalfSizeFallback {
    fn render_half_size(
        &self,
        _path: &Path,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        if cancel.is_cancelled() {
            return Err(ThumbSourceError::Cancelled);
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        let rgb = quadrant_rgb(1024, 768);
        let small_rgb = quadrant_rgb(256, 192);
        Ok(GeneratedThumbs {
            small: EncodedThumb {
                jpeg: encode_jpeg(&small_rgb, 256, 192, 85),
                width: 256,
                height: 192,
            },
            large: EncodedThumb {
                jpeg: encode_jpeg(&rgb, 1024, 768, 85),
                width: 1024,
                height: 768,
            },
            source_width: 1024,
            source_height: 768,
            orientation: 1,
            origin: ThumbOrigin::HalfSize,
        })
    }
}

// TC-INT-LIB-002: orientation 100% upright, 256 & 1024 dimensions, no EXIF, format groups,
// no-embedded-preview falls back to half-size, 0 full RAW decode calls.
#[test]
fn tc_int_lib_002_orientation_dimensions_and_halfsize_fallback() {
    let tmp = tempfile::tempdir().expect("tmp");
    let dir = tmp.path().join("formats");
    fs::create_dir_all(&dir).expect("dir");

    let upright_landscape = quadrant_rgb(1600, 1200);
    let upright_portrait = quadrant_rgb(1200, 1600);

    let mut expected: HashMap<String, (u32, u32, u32, u32, &'static str)> = HashMap::new();

    // Synthetic DNG (RAW) across LibRaw flip orientations 1, 3, 6, 8 (landscape + portrait).
    for exif in [1u8, 3, 6, 8] {
        let (stored, sw, sh) = inverse_orient(&upright_landscape, 1600, 1200, exif);
        let preview_jpg = encode_jpeg(&stored, sw, sh, 92);
        let dng_bytes = make_dng(
            u16::from(exif),
            Some((
                u16::try_from(sw).unwrap(),
                u16::try_from(sh).unwrap(),
                &preview_jpg,
            )),
        );
        let path = dir.join(format!("raw_ori_{exif}.dng"));
        fs::write(&path, dng_bytes).expect("write dng");
        expected.insert(image_id(&path), (256, 192, 1024, 768, "embedded"));
    }

    // Portrait DNG (orientation 6 -> upright 1200x1600 -> thumbs 192x256 and 768x1024).
    {
        let (stored, sw, sh) = inverse_orient(&upright_portrait, 1200, 1600, 6);
        let preview_jpg = encode_jpeg(&stored, sw, sh, 92);
        let dng_bytes = make_dng(
            6,
            Some((
                u16::try_from(sw).unwrap(),
                u16::try_from(sh).unwrap(),
                &preview_jpg,
            )),
        );
        let path = dir.join("raw_portrait_ori_6.dng");
        fs::write(&path, dng_bytes).expect("write portrait dng");
        expected.insert(image_id(&path), (192, 256, 768, 1024, "embedded"));
    }

    // DNG with NO embedded preview -> must use HalfSizeFallback (`source = 'halfsize'`).
    let no_preview_path = dir.join("raw_no_preview.dng");
    fs::write(&no_preview_path, make_dng(1, None)).expect("write no-preview dng");
    expected.insert(
        image_id(&no_preview_path),
        (256, 192, 1024, 768, "halfsize"),
    );

    // JPEG across all 8 EXIF orientations 1..=8.
    for exif in 1u8..=8 {
        let (stored, sw, sh) = inverse_orient(&upright_landscape, 1600, 1200, exif);
        let raw_jpg = encode_jpeg(&stored, sw, sh, 92);
        let jpg_with_exif = inject_exif_orientation(&raw_jpg, u16::from(exif));
        let path = dir.join(format!("jpeg_ori_{exif}.jpg"));
        fs::write(&path, jpg_with_exif).expect("write jpg");
        expected.insert(image_id(&path), (256, 192, 1024, 768, "embedded"));
    }

    // PNG (1600x1200).
    let png_path = dir.join("sample.png");
    fs::write(&png_path, make_png(&upright_landscape, 1600, 1200)).expect("write png");
    expected.insert(image_id(&png_path), (256, 192, 1024, 768, "embedded"));

    // TIFF (orientation 1 and orientation 6).
    for exif in [1u8, 6] {
        let (stored, sw, sh) = inverse_orient(&upright_landscape, 1600, 1200, exif);
        let path = dir.join(format!("sample_ori_{exif}.tif"));
        fs::write(&path, make_tiff(&stored, sw, sh, u16::from(exif))).expect("write tif");
        expected.insert(image_id(&path), (256, 192, 1024, 768, "embedded"));
    }

    let index = Arc::new(LibraryIndex::open(tmp.path().join("index.db")).expect("db"));
    let scan = scan_folder(&index, &dir, false).expect("scan");
    assert_eq!(scan.diff.added.len(), expected.len());

    let exe = PathBuf::from(env!("CARGO_BIN_EXE_literaw-app"));
    let source = Arc::new(ProcessThumbSource::new(DecoderProcessConfig {
        program: exe,
        args: vec!["--thumb-decoder".into()],
        pool_size: 2,
    }));
    let fallback = Arc::new(MockHalfSizeFallback {
        calls: AtomicUsize::new(0),
    });
    let sink = Arc::new(ThumbRecorder::default());
    let svc = ThumbnailService::with_fallback(
        Arc::clone(&index),
        source,
        Some(fallback.clone()),
        sink.clone(),
        ThumbServiceConfig {
            workers: 2,
            screen_tiles: 20,
        },
    );

    let items: Vec<(String, usize)> = scan
        .diff
        .added
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    svc.enqueue_folder(&scan.folder_id, &items, ThumbSize::S256, 0, items.len());
    assert!(
        svc.wait_idle(Duration::from_secs(30)),
        "service did not go idle"
    );

    assert_eq!(fallback.calls.load(Ordering::SeqCst), 1);

    for (id, (w256, h256, w1024, h1024, expected_src)) in &expected {
        let small = svc
            .get_cached(id, ThumbSize::S256)
            .expect("read 256")
            .unwrap_or_else(|| panic!("missing 256 thumb for {id}"));
        let large = svc
            .get_cached(id, ThumbSize::S1024)
            .expect("read 1024")
            .unwrap_or_else(|| panic!("missing 1024 thumb for {id}"));

        assert_eq!(small.origin.as_str(), *expected_src);
        assert_eq!(large.origin.as_str(), *expected_src);
        assert_eq!(small.etag.len(), 16);
        assert_eq!(large.etag.len(), 16);
        assert!(
            !has_exif_segment(&small.jpeg),
            "256 thumb must have no EXIF"
        );
        assert!(
            !has_exif_segment(&large.jpeg),
            "1024 thumb must have no EXIF"
        );

        assert_quadrant_corners(&small.jpeg, *w256, *h256, &format!("{id}/256"));
        assert_quadrant_corners(&large.jpeg, *w1024, *h1024, &format!("{id}/1024"));
    }

    // Both sizes emitted LibThumbReady for every image.
    let ready_events = lock(&sink.ready);
    assert_eq!(ready_events.len(), expected.len() * 2);
}

/// Child-process entry point for TC-INT-LIB-006: aborts the child process on `fuzz_crash` files
/// and decodes all other files through the real thumbnail decoder.
#[test]
#[ignore = "child process helper spawned by tc_int_lib_006"]
fn child_crash_capable_decoder() {
    let code = run_decoder_worker_stdio_with_hook(|path, kind, cancel| {
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.contains("fuzz_crash"))
        {
            std::process::abort();
        }
        decode_and_build_thumbs(path, kind, cancel)
    });
    std::process::exit(code);
}

// TC-INT-LIB-006: 3 corrupt files (truncated, 0-byte, JPEG renamed .NEF) + 1 fuzz-crash file
// + 96 valid files -> 4 error badges with right codes, 96 valid thumbs, 1 decoder restart,
// crash-marked file never retried in the same session.
#[test]
fn tc_int_lib_006_corrupt_files_and_decoder_crash_recovery() {
    let tmp = tempfile::tempdir().expect("tmp");
    let dir = tmp.path().join("Hạnh_Khách_VIP");
    fs::create_dir_all(&dir).expect("dir");

    let valid_rgb = quadrant_rgb(400, 300);
    let valid_jpg = encode_jpeg(&valid_rgb, 400, 300, 85);

    // 96 valid images
    let mut valid_ids = Vec::with_capacity(96);
    for i in 0..96 {
        let p = dir.join(format!("IMG_{i:03}.jpg"));
        fs::write(&p, &valid_jpg).expect("write valid");
        valid_ids.push(image_id(&p));
    }

    // 3 corrupt files
    let trunc_path = dir.join("bad_trunc.jpg");
    fs::write(&trunc_path, &valid_jpg[..valid_jpg.len().min(80)]).expect("trunc");
    let trunc_id = image_id(&trunc_path);

    let zero_path = dir.join("bad_zero.dng");
    fs::write(&zero_path, b"").expect("zero");
    let zero_id = image_id(&zero_path);

    let renamed_nef_path = dir.join("bad_renamed.NEF");
    fs::write(&renamed_nef_path, &valid_jpg).expect("renamed nef");
    let renamed_nef_id = image_id(&renamed_nef_path);

    // 1 fuzz-crash file
    let crash_path = dir.join("fuzz_crash.dng");
    fs::write(&crash_path, b"FUZZCRASH").expect("crash");
    let crash_id = image_id(&crash_path);

    let index = Arc::new(LibraryIndex::open(tmp.path().join("index.db")).expect("db"));
    let scan = scan_folder(&index, &dir, false).expect("scan");
    assert_eq!(scan.diff.added.len(), 100);

    let source = Arc::new(ProcessThumbSource::new(DecoderProcessConfig {
        program: std::env::current_exe().expect("test exe"),
        args: vec![
            "--exact".into(),
            "child_crash_capable_decoder".into(),
            "--ignored".into(),
            "--nocapture".into(),
        ],
        pool_size: 2,
    }));
    let sink = Arc::new(ThumbRecorder::default());
    let svc = ThumbnailService::new(
        Arc::clone(&index),
        source.clone(),
        sink.clone(),
        ThumbServiceConfig {
            workers: 2,
            screen_tiles: 50,
        },
    );

    let items: Vec<(String, usize)> = scan
        .diff
        .added
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    svc.enqueue_folder(&scan.folder_id, &items, ThumbSize::S256, 0, 100);
    assert!(
        svc.wait_idle(Duration::from_secs(30)),
        "service did not go idle"
    );

    // 96 valid images all have cached 256 & 1024 thumbs and no error.
    for id in &valid_ids {
        assert!(svc.get_cached(id, ThumbSize::S256).expect("256").is_some());
        assert!(
            svc.get_cached(id, ThumbSize::S1024)
                .expect("1024")
                .is_some()
        );
    }

    // Check error_code and crash_marked for the 4 bad files.
    let status = |id: &str| -> (Option<String>, i64) {
        let id = id.to_owned();
        index
            .read(move |c| {
                c.query_row(
                    "SELECT error_code, crash_marked FROM images WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
            })
            .expect("query")
    };
    assert_eq!(
        status(&trunc_id),
        (Some(ErrorCode::DecodeCorrupt.as_str().into()), 0)
    );
    assert_eq!(
        status(&zero_id),
        (Some(ErrorCode::DecodeCorrupt.as_str().into()), 0)
    );
    assert_eq!(
        status(&renamed_nef_id),
        (Some(ErrorCode::DecodeUnsupportedCamera.as_str().into()), 0)
    );
    assert_eq!(
        status(&crash_id),
        (Some(ErrorCode::DecodeCorrupt.as_str().into()), 1)
    );

    // Decoder restarted exactly once.
    assert_eq!(source.restart_count(), 1);

    // Re-enqueuing the crash-marked file in the same session must NOT retry it or restart again.
    svc.enqueue(ThumbRequest {
        image_id: crash_id.clone(),
        folder_id: scan.folder_id.clone(),
        size: ThumbSize::S256,
        priority: ThumbPriority::Visible,
        index: Some(0),
    });
    assert!(svc.wait_idle(Duration::from_secs(5)));
    assert_eq!(
        source.restart_count(),
        1,
        "crash-marked file must not be retried"
    );

    // Privacy: no path/folder name in emitted events.
    let serialized = serde_json::to_string(&*lock(&sink.ready)).expect("json");
    for secret in ["Hạnh_Khách_VIP", "bad_trunc", "fuzz_crash"] {
        assert!(!serialized.contains(secret), "leaked {secret}");
    }
}

/// Counting wrapper to verify cache hits never touch the decoder.
struct CountingSource {
    inner: Arc<dyn ThumbSource>,
    calls: AtomicU64,
}

impl ThumbSource for CountingSource {
    fn generate(
        &self,
        path: &Path,
        expected_kind: ImageKind,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.generate(path, expected_kind, cancel)
    }
}

// TC-PERF-LIB-002 (functional cache-hit + invalidation check; throughput measured in benches/thumbs.rs).
#[test]
fn tc_perf_lib_002_cache_hit_skips_decoder_and_invalidates_on_change() {
    let tmp = tempfile::tempdir().expect("tmp");
    let dir = tmp.path().join("cache_check");
    fs::create_dir_all(&dir).expect("dir");

    let rgb = quadrant_rgb(800, 600);
    let jpg = encode_jpeg(&rgb, 800, 600, 85);
    let mut ids = Vec::new();
    for i in 0..10 {
        let p = dir.join(format!("C_{i:02}.jpg"));
        fs::write(&p, &jpg).expect("write");
        ids.push(image_id(&p));
    }

    let index = Arc::new(LibraryIndex::open(tmp.path().join("index.db")).expect("db"));
    let scan = scan_folder(&index, &dir, false).expect("scan");

    let proc_source = Arc::new(ProcessThumbSource::new(DecoderProcessConfig {
        program: PathBuf::from(env!("CARGO_BIN_EXE_literaw-app")),
        args: vec!["--thumb-decoder".into()],
        pool_size: 2,
    }));
    let counting = Arc::new(CountingSource {
        inner: proc_source,
        calls: AtomicU64::new(0),
    });
    let sink = Arc::new(ThumbRecorder::default());
    let svc = ThumbnailService::new(
        Arc::clone(&index),
        counting.clone(),
        sink,
        ThumbServiceConfig {
            workers: 2,
            screen_tiles: 20,
        },
    );

    let items: Vec<(String, usize)> = ids
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    svc.enqueue_folder(&scan.folder_id, &items, ThumbSize::S256, 0, 10);
    assert!(svc.wait_idle(Duration::from_secs(20)));
    assert_eq!(counting.calls.load(Ordering::SeqCst), 10);

    // Enqueue again for 1024 and 256 -> cache hit, 0 extra decoder calls!
    svc.enqueue_folder(&scan.folder_id, &items, ThumbSize::S1024, 0, 10);
    assert!(svc.wait_idle(Duration::from_secs(5)));
    assert_eq!(counting.calls.load(Ordering::SeqCst), 10);

    // Reading all 10 from cache returns valid JPEGs.
    for id in &ids {
        assert!(svc.get_cached(id, ThumbSize::S256).expect("256").is_some());
        assert!(
            svc.get_cached(id, ThumbSize::S1024)
                .expect("1024")
                .is_some()
        );
    }

    // Mutate src_mtime on one image -> get_cached returns None (invalidated).
    let first = ids[0].clone();
    index
        .write(move |c| {
            c.execute(
                "UPDATE images SET src_mtime = src_mtime + 1000 WHERE id = ?1",
                [first],
            )
        })
        .expect("bump mtime");
    assert!(
        svc.get_cached(&ids[0], ThumbSize::S256)
            .expect("stale")
            .is_none()
    );
}

// Dev-only `decoder-inproc` feature check (SPEC-U02 plan §6, T-U02-05).
#[cfg(feature = "decoder-inproc")]
#[test]
fn tc_int_lib_002_inproc_feature_generates_oriented_thumbs() {
    use literaw_app::library::thumb_source::InProcThumbSource;

    let tmp = tempfile::tempdir().expect("tmp");
    let upright = quadrant_rgb(800, 600);
    let (stored, sw, sh) = inverse_orient(&upright, 800, 600, 6);
    let jpg = inject_exif_orientation(&encode_jpeg(&stored, sw, sh, 90), 6);
    let path = tmp.path().join("inproc.jpg");
    fs::write(&path, jpg).expect("write");

    let out = InProcThumbSource
        .generate(&path, ImageKind::Jpeg, &CancellationToken::new())
        .expect("inproc generate");
    assert_quadrant_corners(&out.small.jpeg, 256, 192, "inproc/256");
    assert_quadrant_corners(&out.large.jpeg, 800, 600, "inproc/1024");
}
