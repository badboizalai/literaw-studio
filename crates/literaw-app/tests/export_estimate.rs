//! T-P12-14 — size estimate and file name preview of the export dialog (REQ-P12-25, -26).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    clippy::needless_pass_by_value
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use literaw_app::export::estimate::{EstimateSample, EstimateSamples, estimate, preview_name};
use literaw_app::ipc::error::ErrorCode;
use literaw_io::export::encode::jpeg::JpegEncoder;
use literaw_io::export::encode::tiff::TiffEncoder;
use literaw_io::export::encode::{Encoder, RowInfo};
use literaw_io::export::metadata::EncodedMetadata;
use literaw_io::export::{ExportSettings, Format, Subsampling};
use serde_json::{Value, json};

const L3: u32 = 8;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("literaw-p12-14-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn settings(patch: Value) -> ExportSettings {
    let mut v = json!({
        "format": { "kind": "jpeg", "quality": 92 },
        "colorSpace": "srgb",
        "destination": { "kind": "sameAsSource" }
    });
    for (key, value) in patch.as_object().unwrap() {
        v[key] = value.clone();
    }
    serde_json::from_value(v).unwrap()
}

/// SplitMix64, uniform in 0..1.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

struct Picture {
    w: u32,
    h: u32,
    rgb: Vec<[f32; 3]>,
}

/// A stand-in for a photo (the repo has no real ones): noise octaves with a `1/f`-like fall-off, a few hard edges, and a
/// little sensor noise. Fall-off, contrast and noise vary with `seed`.
fn picture(seed: u64, w: u32, h: u32) -> Picture {
    let mut rng = Rng(seed);
    let falloff = 0.42 + 0.16 * rng.next();
    let contrast = 0.12 + 0.18 * rng.next();
    let noise = 0.008 * rng.next();
    let mut rgb = vec![[0.45_f32; 3]; (w * h) as usize];
    let (mut cell, mut amp) = (256_u32, contrast);
    while cell >= 2 {
        let (gw, gh) = (w / cell + 2, h / cell + 2);
        let grid: Vec<[f32; 3]> = (0..gw * gh)
            .map(|_| {
                let luma = rng.next() - 0.5;
                [0; 3].map(|_| luma + 0.3 * (rng.next() - 0.5))
            })
            .collect();
        for y in 0..h {
            let (gy, fy) = (y / cell, (y % cell) as f32 / cell as f32);
            for x in 0..w {
                let (gx, fx) = (x / cell, (x % cell) as f32 / cell as f32);
                let at = |dx: u32, dy: u32| grid[((gy + dy) * gw + gx + dx) as usize];
                let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
                let px = &mut rgb[(y * w + x) as usize];
                for i in 0..3 {
                    let top = a[i] + (b[i] - a[i]) * fx;
                    let low = c[i] + (d[i] - c[i]) * fx;
                    px[i] += amp * (top + (low - top) * fy);
                }
            }
        }
        cell /= 2;
        amp *= falloff;
    }
    for _ in 0..12 {
        let (cx, cy) = (rng.next() * w as f32, rng.next() * h as f32);
        let r = (0.02 + 0.1 * rng.next()) * w as f32;
        let shift = 0.4 * (rng.next() - 0.5);
        for y in (cy - r).max(0.0) as u32..((cy + r) as u32).min(h) {
            for x in (cx - r).max(0.0) as u32..((cx + r) as u32).min(w) {
                if (x as f32 - cx).hypot(y as f32 - cy) < r {
                    rgb[(y * w + x) as usize]
                        .iter_mut()
                        .for_each(|v| *v += shift);
                }
            }
        }
    }
    for px in &mut rgb {
        for v in px {
            *v = (*v + noise * (rng.next() - 0.5)).clamp(0.0, 1.0);
        }
    }
    Picture { w, h, rgb }
}

impl Picture {
    /// Box filter by `n`.
    fn shrink(&self, n: u32) -> Self {
        let (w, h) = (self.w / n, self.h / n);
        let mut rgb = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0.0_f32; 3];
                for i in 0..n * n {
                    let px = self.rgb[((y * n + i / n) * self.w + x * n + i % n) as usize];
                    for (total, v) in sum.iter_mut().zip(px) {
                        *total += v;
                    }
                }
                rgb.push(sum.map(|v| v / (n * n) as f32));
            }
        }
        Self { w, h, rgb }
    }

    fn sample(&self) -> Arc<EstimateSample> {
        let l3 = self.shrink(L3);
        Arc::new(EstimateSample {
            full: (self.w, self.h),
            width: l3.w,
            height: l3.h,
            rgb: l3
                .rgb
                .iter()
                .flatten()
                .map(|v| (v * 65535.0) as u16)
                .collect(),
        })
    }

    /// Size of the real file.
    fn encoded<E: Encoder>(&self, dir: &Path, name: &str, s: &ExportSettings, bits: u8) -> f64 {
        let rows: Vec<u8> = if bits == 8 {
            self.rgb
                .iter()
                .flatten()
                .map(|v| (v * 255.0).round() as u8)
                .collect()
        } else {
            self.rgb
                .iter()
                .flatten()
                .flat_map(|v| ((v * 65535.0) as u16).to_le_bytes())
                .collect()
        };
        let mut e = E::new_temp(dir, name, s, &[], &EncodedMetadata::default())
            .ok()
            .unwrap();
        e.begin(RowInfo {
            width: self.w,
            height: self.h,
            channels: 3,
            bits,
        })
        .unwrap();
        e.push_band(0, self.h, &rows).unwrap();
        e.finish().unwrap();
        let path = e.commit(true).unwrap();
        std::fs::metadata(path).unwrap().len() as f64
    }
}

// TC-INT-EXP-009 (AC-P12-21): 30 images, JPEG within ±25 %, uncompressed TIFF within ±5 %.
#[test]
fn estimate_is_close_to_the_encoded_size() {
    let dir = TempDir::new();
    let dir = &dir.0;
    let next = AtomicU32::new(0);
    let errors = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, usize::from) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= 30 {
                        return;
                    }
                    let full = picture(u64::from(i) + 1, 2304, 1536);
                    let sample = [full.sample()];
                    let quality = [60, 80, 92][i as usize % 3];
                    let sizes = [(1, json!({ "kind": "none" })), (2, json!({ "kind": "longEdge", "px": 1152 }))];
                    for (n, mode) in sizes {
                        let s = settings(json!({
                            "format": { "kind": "jpeg", "quality": quality },
                            "resize": { "mode": mode },
                            "embedIcc": false
                        }));
                        let real = full.shrink(n).encoded::<JpegEncoder>(dir, &format!("{i}-{n}.jpg"), &s, 8);
                        let error = estimate(&sample, 1, &s).unwrap().bytes / real - 1.0;
                        errors.lock().unwrap().push((error, 0.25, format!("image {i} q{quality} 1/{n}")));
                    }
                    let bits = [8, 16][i as usize % 2];
                    let s = settings(json!({
                        "format": { "kind": "tiff", "bits": bits.to_string(), "compression": "none" }
                    }));
                    let real = full.encoded::<TiffEncoder>(dir, &format!("{i}.tif"), &s, bits);
                    let error = estimate(&sample, 1, &s).unwrap().bytes / real - 1.0;
                    errors.lock().unwrap().push((error, 0.05, format!("image {i} TIFF {bits}")));
                }
            });
        }
    });
    let mut errors = errors.into_inner().unwrap();
    errors.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (error, _, what) in &errors {
        println!("{error:+.3} {what}");
    }
    assert_eq!(errors.len(), 90);
    let bad: Vec<_> = errors.iter().filter(|e| e.0.abs() > e.1).collect();
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn estimate_scales_with_the_selection_and_reacts_to_settings() {
    let sample = [picture(7, 768, 512).sample()];
    let run = |count, patch| estimate(&sample, count, &settings(patch)).unwrap();
    let one = run(1, json!({}));
    let ten = run(10, json!({}));
    assert!((ten.bytes / one.bytes - 10.0).abs() < 1e-6);
    // Uncompressed TIFF has no timed trial encode, so the seconds do not depend on machine load.
    let tiff = json!({ "format": { "kind": "tiff", "bits": "8", "compression": "none" } });
    let (a, b) = (run(1, tiff.clone()), run(10, tiff));
    assert!(a.seconds > 0.0 && (b.seconds / a.seconds - 10.0).abs() < 1e-6);
    let low = run(1, json!({ "format": { "kind": "jpeg", "quality": 40 } }));
    assert!(low.bytes < one.bytes);
    for format in [
        json!({ "kind": "png", "bits": "16" }),
        json!({ "kind": "tiff", "bits": "8", "compression": "lzw" }),
        json!({ "kind": "tiff", "bits": "16", "compression": "deflate" }),
    ] {
        assert!(run(1, json!({ "format": format })).bytes > one.bytes);
    }
}

#[test]
fn estimate_leaves_no_file_behind_and_rejects_bad_input() {
    let marker = format!("literaw-estimate-{}-", std::process::id());
    let left = || {
        std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(&marker))
            .count()
    };
    let samples = EstimateSamples::default();
    let ids = ["a".to_owned(), "b".to_owned()];
    assert_eq!(
        samples.pick(&ids).err().unwrap().code,
        ErrorCode::InvalidState
    );
    samples.publish("b", picture(3, 256, 256).sample());
    let picked = samples.pick(&ids).unwrap();
    assert_eq!(picked.len(), 1);

    let mut s = settings(json!({}));
    s.format = Format::Jpeg {
        quality: 0,
        subsampling: Subsampling::Auto,
        progressive: false,
    };
    let e = estimate(&picked, 2, &s).unwrap_err();
    let e = serde_json::to_value(e).unwrap();
    assert_eq!(e["code"], "E_INVALID_ARG");
    assert_eq!(e["params"]["path"], "/format/quality");

    samples.remove("b");
    assert!(samples.pick(&ids).is_err());
    // The other tests of this process may be encoding right now, so wait for them.
    let deadline = std::time::Instant::now() + std::time::Duration::from_mins(2);
    while left() > 0 {
        assert!(std::time::Instant::now() < deadline, "trial files left");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn name(image: &Path, patch: Value) -> Result<String, Value> {
    preview_name(image, &settings(patch))
        .map(|p| p.name)
        .map_err(|e| serde_json::to_value(e).unwrap()["params"].clone())
}

// AC-P12-21: the previewed name follows format, template, destination and conflicts.
#[test]
fn preview_name_matches_what_the_export_would_write() {
    let dir = TempDir::new();
    let image = dir.0.join("DSC01234.ARW");
    std::fs::write(&image, b"raw").unwrap();

    assert_eq!(name(&image, json!({})).unwrap(), "DSC01234.jpg");
    for (kind, ext) in [("tiff", "tif"), ("png", "png")] {
        let format = json!({ "kind": kind, "bits": "16" });
        assert_eq!(
            name(&image, json!({ "format": format })).unwrap(),
            format!("DSC01234.{ext}")
        );
    }
    let template = json!({ "filenameTemplate": "Khach_{name}_{seq:3}" });
    assert_eq!(name(&image, template).unwrap(), "Khach_DSC01234_001.jpg");
    let template = json!({ "filenameTemplate": "{preset}_{rating}", "presetId": "web" });
    assert_eq!(name(&image, template).unwrap(), "web_0.jpg");

    std::fs::write(dir.0.join("DSC01234.jpg"), b"taken").unwrap();
    assert_eq!(name(&image, json!({})).unwrap(), "DSC01234-1.jpg");
    for mode in ["ask", "skip"] {
        let patch = json!({ "overwrite": mode });
        assert_eq!(name(&image, patch).unwrap(), "DSC01234.jpg");
    }
    let sub = json!({ "destination": { "kind": "subfolder", "name": "Web" } });
    assert_eq!(name(&image, sub).unwrap(), "DSC01234.jpg");
    assert!(!dir.0.join("Web").exists(), "a preview creates nothing");
}

#[test]
fn preview_name_reads_the_capture_date_and_camera_of_the_source() {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../literaw-io/tests/fixtures/exif/source.tif");
    let patch = json!({ "filenameTemplate": "{date:yyyy-MM-dd HHmm} {camera}" });
    assert_eq!(
        name(&source, patch).unwrap(),
        "2026-12-16 1030 X-T5.jpg",
        "fixture values"
    );
}

#[test]
fn preview_name_rejects_bad_settings() {
    let dir = TempDir::new();
    let image = dir.0.join("A.ARW");
    std::fs::write(&image, b"raw").unwrap();
    let e = name(&image, json!({ "filenameTemplate": "{foo}" })).unwrap_err();
    assert_eq!(
        e,
        json!({ "path": "/filenameTemplate", "reason": "unknown_token" })
    );
    let relative = json!({ "destination": { "kind": "folder", "path": "Anh/Xuat" } });
    let e = name(&image, relative).unwrap_err();
    assert_eq!(
        e,
        json!({ "path": "/destination/path", "reason": "not_absolute" })
    );
}
