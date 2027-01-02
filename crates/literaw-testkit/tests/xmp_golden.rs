//! SPEC-L02 T-L02-07 — conditional NFR-036 XMP golden harness (REQ-L02-17, AC-L02-08, BLK-005).
//!
//! Compares LiteRAW renders (imported `.xmp` preset applied at Amount 100) against Legal-approved
//! external reference exports (sRGB 16-bit PNG, same crop), measuring CIEDE2000 overall mean
//! (threshold ≤ 3.0 per DEC-094 / NFR-036) and reporting per-slider-group ΔE00 diagnostics.
//!
//! Only presets with `unsupported.is_empty()` are eligible for ΔE00 scoring. Reference renders are
//! never committed to this repo; when `LITERAW_XMP_REF_DIR` is absent or Legal approval for
//! BLK-005 is not recorded in `testdata/golden/xmp/manifest.json`, `TC-GOLD-XMP-001` reports
//! `skipped(license)` and passes cleanly.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use literaw_color::cat::bradford_xy;
use literaw_color::icc::TargetKind;
use literaw_color::measure::{DeStats, image_stats, xyz_to_lab};
use literaw_color::primaries::{D50_XY, D65_XY, Mat3, REC2020, SRGB, mat_inv, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::geom::frames::Homography;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, MemoryNodeCache, PreviewRequest,
    RenderCtx, SourceColor,
};
use literaw_core::nodes::demosaic::Quality;
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::params::{ChangeSource, DevelopParams, ParamStore, SourceKind};
use literaw_core::pyramid::LinearImage;
use literaw_preset::xmp::{ImportReport, import_xmp};
use literaw_preset::{ApplyPlan, PresetFile, PresetGroup, resolve};
use png::{BitDepth as PngBitDepth, ColorType, Decoder, Encoder};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const MANIFEST_JSON: &str = include_str!("../../../testdata/golden/xmp/manifest.json");
const NFR_036_DELTA_E_MEAN_LIMIT: f64 = 3.0;

#[derive(Debug, Clone, PartialEq, Eq)]
struct LegalApproval {
    blocker: String,
    approved: bool,
    approved_by: Option<String>,
    approved_date: Option<String>,
    evidence_ref: Option<String>,
}

impl LegalApproval {
    fn is_granted(&self) -> bool {
        let non_empty = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.trim().is_empty());
        self.approved
            && non_empty(&self.approved_by)
            && non_empty(&self.approved_date)
            && non_empty(&self.evidence_ref)
    }
}

#[derive(Debug, Clone)]
struct PairSpec {
    image_id: String,
    source: PathBuf,
    preset_id: String,
    preset: PathBuf,
    reference: PathBuf,
    crop: Option<[u32; 4]>,
    groups: Vec<String>,
}

#[derive(Debug, Clone)]
struct XmpGoldenManifest {
    threshold_delta_e_mean: f64,
    min_images: usize,
    min_presets: usize,
    legal_approval: LegalApproval,
    slider_groups: Vec<String>,
    pairs: Vec<PairSpec>,
}

impl XmpGoldenManifest {
    fn parse(raw: &str) -> Result<Self, String> {
        let v: Value =
            serde_json::from_str(raw).map_err(|e| format!("invalid manifest JSON: {e}"))?;
        let approval = &v["legal_approval"];
        let opt_str =
            |obj: &Value, key: &str| obj.get(key).and_then(Value::as_str).map(str::to_owned);
        let legal_approval = LegalApproval {
            blocker: opt_str(approval, "blocker").unwrap_or_else(|| "BLK-005".into()),
            approved: approval
                .get("approved")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            approved_by: opt_str(approval, "approved_by"),
            approved_date: opt_str(approval, "approved_date"),
            evidence_ref: opt_str(approval, "evidence_ref"),
        };
        let threshold_delta_e_mean = v
            .get("threshold_delta_e_mean")
            .and_then(Value::as_f64)
            .ok_or("missing threshold_delta_e_mean")?;
        let min_images = v
            .get("min_images")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(10);
        let min_presets = v
            .get("min_presets")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(10);
        let slider_groups = v
            .get("slider_groups")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        let mut pairs = Vec::new();
        if let Some(arr) = v.get("pairs").and_then(Value::as_array) {
            for (idx, item) in arr.iter().enumerate() {
                let req_str = |key: &str| {
                    item.get(key)
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .ok_or_else(|| format!("pairs[{idx}] missing string field `{key}`"))
                };
                let crop = if let Some(c) = item.get("crop").and_then(Value::as_array) {
                    if c.len() != 4 {
                        return Err(format!(
                            "pairs[{idx}].crop must have 4 elements [x, y, w, h]"
                        ));
                    }
                    let mut rect = [0u32; 4];
                    for (slot, val) in rect.iter_mut().zip(c) {
                        *slot = val
                            .as_u64()
                            .and_then(|n| u32::try_from(n).ok())
                            .ok_or_else(|| format!("pairs[{idx}].crop element must be u32"))?;
                    }
                    Some(rect)
                } else {
                    None
                };
                let groups = item
                    .get("groups")
                    .and_then(Value::as_array)
                    .map(|g| {
                        g.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                pairs.push(PairSpec {
                    image_id: req_str("image_id")?,
                    source: PathBuf::from(req_str("source")?),
                    preset_id: req_str("preset_id")?,
                    preset: PathBuf::from(req_str("preset")?),
                    reference: PathBuf::from(req_str("reference")?),
                    crop,
                    groups,
                });
            }
        }

        Ok(Self {
            threshold_delta_e_mean,
            min_images,
            min_presets,
            legal_approval,
            slider_groups,
            pairs,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
enum LicenseGate {
    SkippedLicense { reason: String },
    Ready(PathBuf),
}

fn check_license_gate(manifest: &XmpGoldenManifest, ref_dir: Option<&Path>) -> LicenseGate {
    if !manifest.legal_approval.is_granted() {
        return LicenseGate::SkippedLicense {
            reason: format!(
                "{}: written Legal approval not recorded in manifest.json",
                manifest.legal_approval.blocker
            ),
        };
    }
    let Some(dir) = ref_dir.filter(|p| !p.as_os_str().is_empty()) else {
        return LicenseGate::SkippedLicense {
            reason: format!(
                "{}: LITERAW_XMP_REF_DIR is not set",
                manifest.legal_approval.blocker
            ),
        };
    };
    if !dir.is_dir() {
        return LicenseGate::SkippedLicense {
            reason: format!(
                "{}: LITERAW_XMP_REF_DIR does not exist ({})",
                manifest.legal_approval.blocker,
                dir.display()
            ),
        };
    }
    LicenseGate::Ready(dir.to_path_buf())
}

#[derive(Debug)]
struct PairResult {
    image_id: String,
    preset_id: String,
    groups: Vec<String>,
    stats: DeStats,
}

#[derive(Debug)]
struct ExcludedPreset {
    image_id: String,
    preset_id: String,
    unsupported_fields: Vec<String>,
}

#[derive(Debug)]
struct GroupSummary {
    pair_count: usize,
    mean_delta_e: f64,
    max_pair_mean: f64,
    max_p95: f64,
}

#[derive(Debug)]
struct GoldenReport {
    threshold_delta_e_mean: f64,
    evaluated_pairs: Vec<PairResult>,
    excluded_unsupported: Vec<ExcludedPreset>,
    unique_images: usize,
    unique_presets: usize,
    overall_mean_delta_e: f64,
    by_slider_group: BTreeMap<String, GroupSummary>,
}

impl GoldenReport {
    fn passed(&self) -> bool {
        !self.evaluated_pairs.is_empty() && self.overall_mean_delta_e <= self.threshold_delta_e_mean
    }

    fn to_json(&self) -> Value {
        let groups: BTreeMap<String, Value> = self
            .by_slider_group
            .iter()
            .map(|(k, g)| {
                (
                    k.clone(),
                    json!({
                        "pair_count": g.pair_count,
                        "mean_delta_e": g.mean_delta_e,
                        "max_pair_mean": g.max_pair_mean,
                        "max_p95": g.max_p95,
                    }),
                )
            })
            .collect();
        let pairs: Vec<Value> = self
            .evaluated_pairs
            .iter()
            .map(|p| {
                json!({
                    "image_id": p.image_id,
                    "preset_id": p.preset_id,
                    "groups": p.groups,
                    "mean_delta_e": p.stats.mean,
                    "p95_delta_e": p.stats.p95,
                    "p99_delta_e": p.stats.p99,
                    "max_delta_e": p.stats.max,
                    "pixels": p.stats.count,
                })
            })
            .collect();
        let excluded: Vec<Value> = self
            .excluded_unsupported
            .iter()
            .map(|e| {
                json!({
                    "image_id": e.image_id,
                    "preset_id": e.preset_id,
                    "unsupported_fields": e.unsupported_fields,
                })
            })
            .collect();
        json!({
            "spec": "SPEC-L02",
            "nfr": "NFR-036",
            "threshold_delta_e_mean": self.threshold_delta_e_mean,
            "passed": self.passed(),
            "unique_images": self.unique_images,
            "unique_presets": self.unique_presets,
            "evaluated_pair_count": self.evaluated_pairs.len(),
            "overall_mean_delta_e": self.overall_mean_delta_e,
            "by_slider_group": groups,
            "pairs": pairs,
            "excluded_unsupported": excluded,
        })
    }
}

struct ColorConverters {
    srgb_to_rec2020: Mat3,
    srgb_to_xyz_d50: Mat3,
    white_d50: [f64; 3],
}

impl ColorConverters {
    fn new() -> Self {
        let srgb_to_xyz = SRGB.rgb_to_xyz().unwrap();
        let rec2020_to_xyz = REC2020.rgb_to_xyz().unwrap();
        let xyz_to_rec2020 = mat_inv(&rec2020_to_xyz).unwrap();
        let srgb_to_rec2020 = mat_mul(&xyz_to_rec2020, &srgb_to_xyz);
        let d65_to_d50 = bradford_xy(D65_XY, D50_XY).unwrap();
        let srgb_to_xyz_d50 = mat_mul(&d65_to_d50, &srgb_to_xyz);
        let white_d50 = D50_XY.to_xyz().unwrap();
        Self {
            srgb_to_rec2020,
            srgb_to_xyz_d50,
            white_d50,
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn srgb_to_working_rec2020(&self, srgb: [f64; 3]) -> [f32; 4] {
        let lin = srgb.map(|c| Transfer::Srgb.decode(c));
        let w = mat_vec(&self.srgb_to_rec2020, lin);
        [w[0] as f32, w[1] as f32, w[2] as f32, 1.0]
    }

    fn srgb_to_lab_d50(&self, srgb: [f64; 3]) -> [f64; 3] {
        let lin = srgb.map(|c| Transfer::Srgb.decode(c));
        let xyz = mat_vec(&self.srgb_to_xyz_d50, lin);
        xyz_to_lab(xyz, self.white_d50)
    }
}

struct RgbImage {
    width: u32,
    height: u32,
    /// Encoded sRGB pixels in `[0.0, 1.0]`.
    pixels: Vec<[f64; 3]>,
}

impl RgbImage {
    fn crop(&self, rect: [u32; 4]) -> Result<Self, String> {
        let [x, y, w, h] = rect;
        if w == 0 || h == 0 || x.saturating_add(w) > self.width || y.saturating_add(h) > self.height
        {
            return Err(format!(
                "crop {rect:?} out of bounds for {}x{}",
                self.width, self.height
            ));
        }
        let mut pixels = Vec::with_capacity((w as usize) * (h as usize));
        for row in y..y + h {
            let start = (row as usize) * (self.width as usize) + (x as usize);
            pixels.extend_from_slice(&self.pixels[start..start + w as usize]);
        }
        Ok(Self {
            width: w,
            height: h,
            pixels,
        })
    }
}

fn read_srgb_png(path: &Path) -> Result<RgbImage, String> {
    let file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let decoder = Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("decode PNG header {}: {e}", path.display()))?;
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("decode PNG frame {}: {e}", path.display()))?;
    let bytes = &buf[..info.buffer_size()];
    let channels = match info.color_type {
        ColorType::Rgb => 3usize,
        ColorType::Rgba => 4usize,
        other => {
            return Err(format!(
                "unsupported PNG color type {other:?} in {}",
                path.display()
            ));
        }
    };
    let pixel_count = (info.width as usize) * (info.height as usize);
    let mut pixels = Vec::with_capacity(pixel_count);
    match info.bit_depth {
        PngBitDepth::Sixteen => {
            let stride = channels * 2;
            for chunk in bytes.chunks_exact(stride) {
                let ch = |i: usize| {
                    f64::from(u16::from_be_bytes([chunk[i * 2], chunk[i * 2 + 1]])) / 65535.0
                };
                pixels.push([ch(0), ch(1), ch(2)]);
            }
        }
        PngBitDepth::Eight => {
            for chunk in bytes.chunks_exact(channels) {
                pixels.push([
                    f64::from(chunk[0]) / 255.0,
                    f64::from(chunk[1]) / 255.0,
                    f64::from(chunk[2]) / 255.0,
                ]);
            }
        }
        other => {
            return Err(format!(
                "unsupported PNG bit depth {other:?} in {}",
                path.display()
            ));
        }
    }
    Ok(RgbImage {
        width: info.width,
        height: info.height,
        pixels,
    })
}

fn write_srgb_png_16(path: &Path, img: &RgbImage) {
    let file = File::create(path).unwrap();
    let mut encoder = Encoder::new(BufWriter::new(file), img.width, img.height);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(PngBitDepth::Sixteen);
    let mut writer = encoder.write_header().unwrap();
    let mut raw = Vec::with_capacity(img.pixels.len() * 6);
    for &[r, g, b] in &img.pixels {
        for c in [r, g, b] {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let v = (c.clamp(0.0, 1.0) * 65535.0).round() as u16;
            raw.extend_from_slice(&v.to_be_bytes());
        }
    }
    writer.write_image_data(&raw).unwrap();
}

/// Flattens a nested JSON object into `/a/b/c` pointer leaves, skipping `wb.relative` handled
/// separately if needed.
fn flatten_overlay(prefix: &str, value: &Value, out: &mut BTreeMap<String, Value>) {
    if let Some(map) = value.as_object() {
        for (k, v) in map {
            let next = format!("{prefix}/{k}");
            if v.is_object() {
                flatten_overlay(&next, v, out);
            } else {
                out.insert(next, v.clone());
            }
        }
    }
}

/// Applies an imported `PresetFile` at Amount 100 onto default `DevelopParams`.
fn apply_preset_amount_100(preset: &PresetFile) -> Result<DevelopParams, String> {
    let defaults = DevelopParams::defaults_for(SourceKind::Raw);
    let base = serde_json::to_value(&defaults).map_err(|e| e.to_string())?;
    let mut b = BTreeMap::new();
    flatten_overlay("", &preset.params, &mut b);
    let a = b
        .keys()
        .map(|p| (p.clone(), base.pointer(p).cloned().unwrap_or(Value::Null)))
        .collect();
    let groups: Vec<PresetGroup> = if preset.groups.is_empty() {
        vec![PresetGroup::Tone, PresetGroup::Color]
    } else {
        preset.groups.clone()
    };
    let plan = ApplyPlan {
        preset_id: preset.id.clone(),
        preset_hash: [0; 32],
        groups,
        a,
        b,
        wb_a: None,
    };
    let patch = resolve(&plan, 1.0).map_err(|e| format!("resolve preset {}: {e}", preset.id))?;
    let mut store = ParamStore::new(defaults, SourceKind::Raw);
    store
        .apply_merge_patch(&patch, None, None, ChangeSource::Preset)
        .map_err(|e| format!("apply preset {}: {e}", preset.id))?;
    Ok(store.get().clone())
}

fn render_literaw_srgb(
    source: &RgbImage,
    params: &DevelopParams,
    conv: &ColorConverters,
) -> Result<RgbImage, String> {
    let data: Vec<[f32; 4]> = source
        .pixels
        .iter()
        .map(|&px| conv.srgb_to_working_rec2020(px))
        .collect();
    let linear = LinearImage {
        w: source.width,
        h: source.height,
        data,
    };
    let exec = DevelopExecutor::new(
        DevelopConfig {
            color: SourceColor::WorkingRgb,
            long_edge_l0: source.width.max(source.height),
            noise_model: None,
            cfa: None,
            lut_loader: None,
        },
        Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 64 << 20,
        })),
    )
    .map_err(|e| format!("DevelopExecutor::new failed: {e}"))?;
    let ctx = RenderCtx {
        source_fast_hash: "xmp-golden".into(),
        decoder_version: "xmp-golden-1".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    };
    let map = GeomMap {
        src_size: (source.width, source.height),
        out_size: (source.width, source.height),
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(1),
        h: Homography::IDENTITY.h,
        h_inv: Homography::IDENTITY.h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    };
    let output = Arc::new(
        OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: false,
            },
            None,
        )
        .map_err(|e| format!("OutputTransform::new failed: {e}"))?,
    );
    let cancel = CancellationToken::new();
    let req = PreviewRequest {
        params,
        map: &map,
        ctx: &ctx,
        session: "xmp-golden",
        level: 0,
        quality: Quality::Export,
        pyramid_gen: 0,
        output: Some(output),
        cancel: &cancel,
    };
    let frame = exec
        .render_linear(&linear, &req)
        .map_err(|e| format!("render_linear failed: {e}"))?;
    let pixels = frame
        .rgba8
        .chunks_exact(4)
        .map(|px| {
            [
                f64::from(px[0]) / 255.0,
                f64::from(px[1]) / 255.0,
                f64::from(px[2]) / 255.0,
            ]
        })
        .collect();
    Ok(RgbImage {
        width: frame.width,
        height: frame.height,
        pixels,
    })
}

fn slider_groups_from_report(report: &ImportReport) -> Vec<String> {
    let mut groups = BTreeSet::new();
    for field in report.mapped.iter().chain(&report.approximated) {
        let bucket = match field.target.as_deref() {
            Some(t)
                if t.starts_with("exposure.")
                    || t.starts_with("tone.")
                    || t.starts_with("presence.") =>
            {
                "tone"
            }
            Some(t) if t.starts_with("curve.") => "curve",
            Some(t) if t.starts_with("hsl.") || t == "vibrance" || t == "saturation" => "hsl",
            Some(t) if t.starts_with("grading.") => "grading",
            Some(t) if t.starts_with("wb.") => "wb",
            Some(t) if t.starts_with("sharpen.") || t.starts_with("denoise.") => "detail",
            Some(t) if t.starts_with("effects.") => "effects",
            Some(t) if t.starts_with("lens.") => "lens",
            _ => {
                let name = field
                    .group_key
                    .strip_prefix("common.xmp_import.field.")
                    .unwrap_or(&field.group_key);
                if name == "basic" { "tone" } else { name }
            }
        };
        groups.insert(bucket.to_owned());
    }
    groups.into_iter().collect()
}

enum PairOutcome {
    Evaluated(PairResult),
    Excluded(ExcludedPreset),
    EmptyPreset,
}

fn evaluate_pair(
    pair: &PairSpec,
    ref_dir: &Path,
    conv: &ColorConverters,
) -> Result<PairOutcome, String> {
    let preset_path = ref_dir.join(&pair.preset);
    let xmp_bytes = fs::read(&preset_path)
        .map_err(|e| format!("read preset {}: {e}", preset_path.display()))?;
    let file_name = preset_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("preset.xmp");
    let imported = import_xmp(&xmp_bytes, file_name)
        .map_err(|e| format!("import {}: {e}", preset_path.display()))?;

    // REQ-L02-17: only presets with `unsupported == ∅` enter ΔE00 scoring.
    if !imported.report.unsupported.is_empty() {
        return Ok(PairOutcome::Excluded(ExcludedPreset {
            image_id: pair.image_id.clone(),
            preset_id: pair.preset_id.clone(),
            unsupported_fields: imported
                .report
                .unsupported
                .iter()
                .map(|f| f.crs.clone())
                .collect(),
        }));
    }

    let Some(preset_file) = imported.preset.as_ref() else {
        return Ok(PairOutcome::EmptyPreset);
    };
    let params = apply_preset_amount_100(preset_file)?;

    let source_img = read_srgb_png(&ref_dir.join(&pair.source))?;
    let mut ref_img = read_srgb_png(&ref_dir.join(&pair.reference))?;
    let mut actual_img = render_literaw_srgb(&source_img, &params, conv)?;
    if let Some(crop) = pair.crop {
        actual_img = actual_img.crop(crop)?;
        if (ref_img.width, ref_img.height) == (source_img.width, source_img.height) {
            ref_img = ref_img.crop(crop)?;
        }
    }
    if (actual_img.width, actual_img.height) != (ref_img.width, ref_img.height) {
        return Err(format!(
            "pair {}/{}: rendered {}x{} != reference {}x{}",
            pair.image_id,
            pair.preset_id,
            actual_img.width,
            actual_img.height,
            ref_img.width,
            ref_img.height
        ));
    }

    let actual_lab: Vec<[f64; 3]> = actual_img
        .pixels
        .iter()
        .map(|&p| conv.srgb_to_lab_d50(p))
        .collect();
    let ref_lab: Vec<[f64; 3]> = ref_img
        .pixels
        .iter()
        .map(|&p| conv.srgb_to_lab_d50(p))
        .collect();
    let stats = image_stats(&actual_lab, &ref_lab, None);
    let groups = if pair.groups.is_empty() {
        slider_groups_from_report(&imported.report)
    } else {
        pair.groups.clone()
    };

    Ok(PairOutcome::Evaluated(PairResult {
        image_id: pair.image_id.clone(),
        preset_id: pair.preset_id.clone(),
        groups,
        stats,
    }))
}

fn evaluate_suite(manifest: &XmpGoldenManifest, ref_dir: &Path) -> Result<GoldenReport, String> {
    let conv = ColorConverters::new();
    let mut evaluated_pairs = Vec::new();
    let mut excluded_unsupported = Vec::new();
    let mut images = BTreeSet::new();
    let mut presets = BTreeSet::new();
    let mut group_buckets: BTreeMap<String, Vec<&DeStats>> = BTreeMap::new();

    for pair in &manifest.pairs {
        match evaluate_pair(pair, ref_dir, &conv)? {
            PairOutcome::Evaluated(result) => {
                images.insert(result.image_id.clone());
                presets.insert(result.preset_id.clone());
                evaluated_pairs.push(result);
            }
            PairOutcome::Excluded(excluded) => excluded_unsupported.push(excluded),
            PairOutcome::EmptyPreset => {}
        }
    }

    for pair in &evaluated_pairs {
        for group in &pair.groups {
            group_buckets
                .entry(group.clone())
                .or_default()
                .push(&pair.stats);
        }
    }

    #[allow(clippy::cast_precision_loss)]
    let overall_mean_delta_e = if evaluated_pairs.is_empty() {
        0.0
    } else {
        evaluated_pairs.iter().map(|p| p.stats.mean).sum::<f64>() / evaluated_pairs.len() as f64
    };

    #[allow(clippy::cast_precision_loss)]
    let by_slider_group = group_buckets
        .into_iter()
        .map(|(group, items)| {
            let count = items.len();
            let mean_delta_e = items.iter().map(|s| s.mean).sum::<f64>() / count as f64;
            let max_pair_mean = items.iter().map(|s| s.mean).fold(0.0, f64::max);
            let max_p95 = items.iter().map(|s| s.p95).fold(0.0, f64::max);
            (
                group,
                GroupSummary {
                    pair_count: count,
                    mean_delta_e,
                    max_pair_mean,
                    max_p95,
                },
            )
        })
        .collect();

    Ok(GoldenReport {
        threshold_delta_e_mean: manifest.threshold_delta_e_mean,
        evaluated_pairs,
        excluded_unsupported,
        unique_images: images.len(),
        unique_presets: presets.len(),
        overall_mean_delta_e,
        by_slider_group,
    })
}

// TC-GOLD-XMP-001
#[test]
fn xmp_golden_respects_blk005_license_gate() {
    let manifest = XmpGoldenManifest::parse(MANIFEST_JSON).unwrap();
    assert!(
        (manifest.threshold_delta_e_mean - NFR_036_DELTA_E_MEAN_LIMIT).abs() < 1e-9,
        "DEC-094 / NFR-036 threshold must be 3.0"
    );
    assert_eq!(manifest.legal_approval.blocker, "BLK-005");
    assert!(manifest.min_images >= 10 && manifest.min_presets >= 10);
    assert!(
        ["tone", "curve", "hsl", "grading"]
            .iter()
            .all(|g| manifest.slider_groups.iter().any(|s| s == g)),
        "manifest must list core slider diagnostic groups"
    );

    // Ensure no reference images are committed in testdata/golden/xmp/ (BLK-005).
    let golden_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/golden/xmp");
    for entry in fs::read_dir(&golden_dir).unwrap() {
        let path = entry.unwrap().path();
        assert_eq!(
            path.file_name().and_then(|s| s.to_str()),
            Some("manifest.json"),
            "reference renders must never be committed to {}",
            golden_dir.display()
        );
    }

    let env_dir = std::env::var_os("LITERAW_XMP_REF_DIR").map(PathBuf::from);
    let ref_dir = match check_license_gate(&manifest, env_dir.as_deref()) {
        LicenseGate::SkippedLicense { reason } => {
            eprintln!("TC-GOLD-XMP-001: skipped(license) — {reason}");
            return;
        }
        LicenseGate::Ready(dir) => dir,
    };

    let report = evaluate_suite(&manifest, &ref_dir).unwrap();
    let report_path = std::env::var_os("LITERAW_XMP_REPORT_OUT").map_or_else(
        || PathBuf::from("target/xmp-golden-report.json"),
        PathBuf::from,
    );
    if let Some(parent) = report_path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(
        &report_path,
        serde_json::to_string_pretty(&report.to_json()).unwrap(),
    )
    .unwrap();

    eprintln!(
        "TC-GOLD-XMP-001: {} pairs ({} images × {} presets), overall ΔE00 mean = {:.3} (limit ≤ {:.1}), report = {}",
        report.evaluated_pairs.len(),
        report.unique_images,
        report.unique_presets,
        report.overall_mean_delta_e,
        report.threshold_delta_e_mean,
        report_path.display()
    );
    for (group, summary) in &report.by_slider_group {
        eprintln!(
            "  group {group}: pairs={}, mean ΔE00={:.3}, max_pair_mean={:.3}, max_p95={:.3}",
            summary.pair_count, summary.mean_delta_e, summary.max_pair_mean, summary.max_p95
        );
    }

    assert!(
        report.unique_images >= manifest.min_images
            && report.unique_presets >= manifest.min_presets,
        "AC-L02-08 requires ≥ {} images × ≥ {} eligible presets, got {} × {}",
        manifest.min_images,
        manifest.min_presets,
        report.unique_images,
        report.unique_presets
    );
    assert!(
        report.passed(),
        "NFR-036 failed: overall ΔE00 mean {:.3} > {:.1}",
        report.overall_mean_delta_e,
        report.threshold_delta_e_mean
    );
}

fn synthetic_chart(w: u32, h: u32) -> RgbImage {
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let fx = f64::from(x) / f64::from(w.max(1));
            let fy = f64::from(y) / f64::from(h.max(1));
            pixels.push([
                0.15 + 0.65 * fx,
                0.15 + 0.65 * fy,
                0.20 + 0.55 * (1.0 - 0.5 * (fx + fy)),
            ]);
        }
    }
    RgbImage {
        width: w,
        height: h,
        pixels,
    }
}

fn make_xmp(attrs: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
    crs:Version="15.4"
    crs:ProcessVersion="15.4"
    {attrs}/>
 </rdf:RDF>
</x:xmpmeta>"#
    )
}

// TC-GOLD-XMP-001
#[test]
fn xmp_golden_license_gate_requires_approval_and_dir() {
    let dir = tempfile::tempdir().unwrap();
    let unapproved = XmpGoldenManifest::parse(MANIFEST_JSON).unwrap();
    assert!(matches!(
        check_license_gate(&unapproved, Some(dir.path())),
        LicenseGate::SkippedLicense { .. }
    ));

    let mut approved = unapproved;
    approved.legal_approval = LegalApproval {
        blocker: "BLK-005".into(),
        approved: true,
        approved_by: Some("Legal Counsel".into()),
        approved_date: Some("2027-01-02".into()),
        evidence_ref: Some("LEGAL-2027-001".into()),
    };
    assert!(matches!(
        check_license_gate(&approved, None),
        LicenseGate::SkippedLicense { .. }
    ));
    assert!(matches!(
        check_license_gate(&approved, Some(&dir.path().join("missing"))),
        LicenseGate::SkippedLicense { .. }
    ));
    assert_eq!(
        check_license_gate(&approved, Some(dir.path())),
        LicenseGate::Ready(dir.path().to_path_buf())
    );
}

// TC-GOLD-XMP-001
#[test]
fn xmp_golden_pipeline_computes_delta_e_by_slider_group_and_filters_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let conv = ColorConverters::new();
    let mut approved_manifest = XmpGoldenManifest::parse(MANIFEST_JSON).unwrap();
    approved_manifest.legal_approval = LegalApproval {
        blocker: "BLK-005".into(),
        approved: true,
        approved_by: Some("Legal Counsel".into()),
        approved_date: Some("2027-01-02".into()),
        evidence_ref: Some("LEGAL-2027-001".into()),
    };
    let source = synthetic_chart(32, 32);
    let src_rel = PathBuf::from("source.png");
    write_srgb_png_16(&dir.path().join(&src_rel), &source);

    let presets: [(&str, &str); 4] = [
        (
            "p_tone",
            r#"crs:Exposure2012="+0.35" crs:Contrast2012="+15""#,
        ),
        (
            "p_hsl",
            r#"crs:HueAdjustmentOrange="+10" crs:SaturationAdjustmentBlue="-15""#,
        ),
        (
            "p_grading",
            r#"crs:ColorGradeShadowHue="210" crs:ColorGradeShadowSat="20""#,
        ),
        (
            "p_unsupported",
            r#"crs:Exposure2012="+0.20" crs:CameraProfile="Adobe Vivid""#,
        ),
    ];

    let mut pairs = Vec::new();
    for (id, attrs) in presets {
        let xmp_rel = PathBuf::from(format!("{id}.xmp"));
        let xmp_text = make_xmp(attrs);
        fs::write(dir.path().join(&xmp_rel), &xmp_text).unwrap();

        let ref_rel = PathBuf::from(format!("{id}_ref.png"));
        let imported = import_xmp(xmp_text.as_bytes(), &format!("{id}.xmp")).unwrap();
        let params = apply_preset_amount_100(imported.preset.as_ref().unwrap()).unwrap();
        let rendered = render_literaw_srgb(&source, &params, &conv).unwrap();
        write_srgb_png_16(&dir.path().join(&ref_rel), &rendered);

        pairs.push(PairSpec {
            image_id: "img01".into(),
            source: src_rel.clone(),
            preset_id: id.into(),
            preset: xmp_rel,
            reference: ref_rel,
            crop: Some([4, 4, 24, 24]),
            groups: Vec::new(),
        });
    }

    approved_manifest.pairs = pairs.clone();
    let report = evaluate_suite(&approved_manifest, dir.path()).unwrap();

    // Unsupported preset must be excluded (REQ-L02-17).
    assert_eq!(report.evaluated_pairs.len(), 3);
    assert_eq!(report.excluded_unsupported.len(), 1);
    assert_eq!(report.excluded_unsupported[0].preset_id, "p_unsupported");
    assert!(
        report.excluded_unsupported[0]
            .unsupported_fields
            .contains(&"CameraProfile".to_owned())
    );

    // Identical render vs 16-bit sRGB reference has ΔE00 ≈ 0 and passes ≤ 3.0.
    assert!(report.passed(), "expected pass, got {report:?}");
    assert!(
        report.overall_mean_delta_e < 0.05,
        "self-reference ΔE00 mean should be near 0, got {}",
        report.overall_mean_delta_e
    );

    // Per-slider-group diagnostics must contain tone, hsl, and grading.
    for group in ["tone", "hsl", "grading"] {
        let g = report.by_slider_group.get(group).unwrap_or_else(|| {
            panic!(
                "missing slider group `{group}` in {:?}",
                report.by_slider_group
            )
        });
        assert_eq!(g.pair_count, 1);
        assert!(g.mean_delta_e < 0.05);
    }

    // JSON report structure check.
    let report_json = report.to_json();
    assert_eq!(report_json["passed"], json!(true));
    assert_eq!(report_json["evaluated_pair_count"], json!(3));

    // 3. Perturbed reference exceeding ΔE00 > 3.0 must fail the NFR-036 threshold.
    let shifted_ref = RgbImage {
        width: 32,
        height: 32,
        pixels: vec![[0.95, 0.05, 0.05]; 32 * 32],
    };
    write_srgb_png_16(&dir.path().join("p_tone_ref.png"), &shifted_ref);
    approved_manifest.pairs = vec![pairs[0].clone()];
    let bad_report = evaluate_suite(&approved_manifest, dir.path()).unwrap();
    assert!(
        !bad_report.passed(),
        "large color shift should fail NFR-036 threshold, got mean ΔE00 = {}",
        bad_report.overall_mean_delta_e
    );
    assert!(bad_report.overall_mean_delta_e > NFR_036_DELTA_E_MEAN_LIMIT);
}
