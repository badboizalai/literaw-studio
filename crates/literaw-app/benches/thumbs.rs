//! Thumbnail throughput benchmark (SPEC-U02 TC-PERF-LIB-002, DEC-024):
//! - First-time generation: 200 synthetic DNGs with 2560×1706 embedded JPEG previews →
//!   isolated child decoder pool (`ProcessThumbSource`) → Lanczos3 → turbojpeg q85 (256+1024) →
//!   SQLite `index.db` (target ≥ 50 images/s on Tier B SSD).
//! - Cache read: 200 thumbnails read from SQLite `index.db` (target ≥ 150 images/s).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::cast_possible_truncation
)]

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use literaw_app::library::thumb_source::{
    DecoderProcessConfig, ProcessThumbSource, default_pool_size, run_decoder_worker_stdio,
};
use literaw_app::library::thumbs::{ThumbServiceConfig, ThumbnailService};
use literaw_app::library::{LibChanged, LibScanProgress, LibrarySink, ThumbSize};
use literaw_io::library::{LibraryIndex, scan_folder};
use turbojpeg::{Compressor, PixelFormat, Subsamp};

struct NoopSink;
impl LibrarySink for NoopSink {
    fn scan_progress(&self, _event: LibScanProgress) {}
    fn changed(&self, _event: LibChanged) {}
}

fn make_preview_jpeg(seed: u32) -> Vec<u8> {
    let (w, h) = (2560usize, 1706usize);
    let mut s = 0x9E37_79B9u32.wrapping_mul(seed + 1);
    let mut px = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            for ch in 0..3 {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                px[(y * w + x) * 3 + ch] = ((x * (ch + 1) / 12 + y / 7 + seed as usize * 13) as u8)
                    .wrapping_add((s >> 28) as u8);
            }
        }
    }
    let mut c = Compressor::new().expect("compressor");
    c.set_quality(90).expect("quality");
    c.set_subsamp(Subsamp::Sub2x2).expect("subsamp");
    c.compress_to_vec(turbojpeg::Image {
        pixels: &px,
        width: w,
        pitch: w * 3,
        height: h,
        format: PixelFormat::RGB,
    })
    .expect("compress")
}

fn make_dng(preview_jpg: &[u8]) -> Vec<u8> {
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
        short(274, 1),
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
    push_ifd(&mut out, ifd0, &raw, false);
    push_ifd(
        &mut out,
        vec![
            long(254, 1),
            long(256, 2560),
            long(257, 1706),
            (258, 3, 3, vec![8, 0, 8, 0, 8, 0]),
            short(259, 7),
            short(262, 6),
            long(273, 0),
            short(277, 3),
            long(278, 1706),
            long(279, u32::try_from(preview_jpg.len()).expect("len")),
        ],
        preview_jpg,
        true,
    );
    out
}

fn main() {
    const COUNT: usize = 200;
    const UNIQUE: usize = 16;

    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--thumb-decoder")
    {
        std::process::exit(run_decoder_worker_stdio());
    }

    let tmp = tempfile::tempdir().expect("tmp");
    let dir = tmp.path().join("raws");
    fs::create_dir_all(&dir).expect("dir");

    let templates: Vec<Vec<u8>> = (0..UNIQUE)
        .map(|k| make_dng(&make_preview_jpeg(u32::try_from(k).expect("k"))))
        .collect();
    for i in 0..COUNT {
        let p = dir.join(format!("IMG_{i:04}.dng"));
        if i < UNIQUE {
            fs::write(&p, &templates[i]).expect("write");
        } else {
            let src = dir.join(format!("IMG_{:04}.dng", i % UNIQUE));
            if fs::hard_link(&src, &p).is_err() {
                fs::write(&p, &templates[i % UNIQUE]).expect("copy");
            }
        }
    }

    let index = Arc::new(LibraryIndex::open(tmp.path().join("index.db")).expect("db"));
    let scan = scan_folder(&index, &dir, false).expect("scan");
    assert_eq!(scan.diff.added.len(), COUNT);

    let pool_size = default_pool_size();
    let cfg = DecoderProcessConfig::current_exe(pool_size).expect("exe");
    let source = Arc::new(ProcessThumbSource::new(cfg));
    let svc = ThumbnailService::new(
        Arc::clone(&index),
        source,
        Arc::new(NoopSink),
        ThumbServiceConfig {
            workers: pool_size,
            screen_tiles: 40,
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

    let t0 = Instant::now();
    svc.enqueue_folder(&scan.folder_id, &items, ThumbSize::S256, 0, 40);
    assert!(svc.wait_idle(Duration::from_mins(2)), "bench timed out");
    let count_f = f64::from(u32::try_from(COUNT).expect("count"));
    let gen_secs = t0.elapsed().as_secs_f64();
    let gen_rate = count_f / gen_secs;

    let t1 = Instant::now();
    let mut bytes_256 = 0usize;
    for (id, _) in &items {
        let thumb = svc
            .get_cached(id, ThumbSize::S256)
            .expect("read")
            .expect("cached 256");
        bytes_256 += thumb.jpeg.len();
    }
    let cache_256_secs = t1.elapsed().as_secs_f64();
    let cache_256_rate = count_f / cache_256_secs;

    let t2 = Instant::now();
    let mut bytes_1024 = 0usize;
    for (id, _) in &items {
        let thumb = svc
            .get_cached(id, ThumbSize::S1024)
            .expect("read")
            .expect("cached 1024");
        bytes_1024 += thumb.jpeg.len();
    }
    let cache_1024_secs = t2.elapsed().as_secs_f64();
    let cache_1024_rate = count_f / cache_1024_secs;

    println!(
        "{{\"tc\":\"TC-PERF-LIB-002\",\"count\":{COUNT},\"procs\":{pool_size},\"first_time_secs\":{gen_secs:.3},\"first_time_per_s\":{gen_rate:.1},\"cache_256_per_s\":{cache_256_rate:.1},\"cache_1024_per_s\":{cache_1024_rate:.1},\"avg_256_b\":{},\"avg_1024_b\":{}}}",
        bytes_256 / COUNT,
        bytes_1024 / COUNT
    );
}
