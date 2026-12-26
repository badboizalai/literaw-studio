//! SPEC-P04 T-P04-17 — Golden ColorChecker: TC-GOLD-COLOR-001 (SYN-CC gate) và
//! TC-GOLD-COLOR-002 (CC-RAW khung báo cáo, chạy ở chế độ `report_only` cho tới khi có CC-RAW +
//! `vn_neutral` v1 từ IMP-COL-006).
//!
//! Đặt trong `crates/literaw-testkit/tests/` vì crate `literaw-golden` không tồn tại trong repo
//! (mọi golden test đều nằm trong `literaw-testkit/tests/`).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used
)]

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::measure::{DeStats, Mt0, delta_e_2000, fit_exposure, image_stats};
use literaw_color::primaries::{Mat3, REC2020, Vec3, mat_vec};
use literaw_core::nodes::color_base::{ColorBaseSource, color_base_px};
use literaw_core::nodes::demosaic::hq::hq_cpu;
use literaw_core::nodes::demosaic::normalize::NormMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::params::{DevelopParams, SourceKind};
use serde_json::Value;

/// Ngưỡng AC-P04-12 / `golden-manifest.json` cho TC-GOLD-COLOR-001.
const GATE_LUTHER_MAX: f64 = 0.5;
const GATE_NONLUTHER_MEAN: f64 = 3.0;

/// Ngưỡng REQ-P04-18 / `golden-manifest.json` cho TC-GOLD-COLOR-002.
const GATE_VN_NEUTRAL_MEAN: f64 = 3.0;
const GATE_VN_NEUTRAL_MAX: f64 = 6.0;
const TARGET_CAMERA_MATRIX_MEAN: f64 = 4.0;
const TARGET_CAMERA_MATRIX_MAX: f64 = 9.0;

/// Chỉ số 0-based của ô xám 20–23 (dùng cho WB, plan §3.11) và 19–24 (dùng cho khớp phơi sáng).
const WB_GREY_PATCHES: std::ops::RangeInclusive<usize> = 19..=22;
const EXP_GREY_PATCHES: std::ops::RangeInclusive<usize> = 18..=23;

#[derive(Debug, Clone, Copy)]
struct PatchRoi {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

#[derive(Debug, Clone)]
struct SkinPatchReport {
    lab: Vec3,
    c_star: f64,
    hue_lab_deg: f64,
    de00: f64,
}

#[derive(Debug, Clone)]
struct CcReportRow {
    body: String,
    illuminant: String,
    profile: String,
    stats: DeStats,
    patch_1_dark_skin: SkinPatchReport,
    patch_2_light_skin: SkinPatchReport,
    pass_vn_neutral_gate: bool,
    pass_camera_matrix_target: bool,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repo root")
        .to_path_buf()
}

fn syn_cc_dir() -> PathBuf {
    repo_root().join("testdata/color/syn-cc")
}

fn parse_mat3(v: &Value) -> Mat3 {
    let rows = v.as_array().expect("mat3 rows");
    assert_eq!(rows.len(), 3);
    std::array::from_fn(|r| {
        let cols = rows[r].as_array().expect("mat3 cols");
        assert_eq!(cols.len(), 3);
        std::array::from_fn(|c| cols[c].as_f64().expect("mat3 elem"))
    })
}

fn parse_vec3_list(v: &Value) -> Vec<Vec3> {
    v.as_array()
        .expect("vec3 list")
        .iter()
        .map(|row| {
            let a = row.as_array().expect("vec3");
            assert_eq!(a.len(), 3);
            [
                a[0].as_f64().expect("x"),
                a[1].as_f64().expect("y"),
                a[2].as_f64().expect("z"),
            ]
        })
        .collect()
}

fn parse_rois(v: &Value) -> Vec<PatchRoi> {
    v.as_array()
        .expect("rois")
        .iter()
        .map(|r| PatchRoi {
            x: r["x"].as_u64().expect("x") as usize,
            y: r["y"].as_u64().expect("y") as usize,
            w: r["w"].as_u64().expect("w") as usize,
            h: r["h"].as_u64().expect("h") as usize,
        })
        .collect()
}

fn read_f32_le(path: &Path) -> Vec<f32> {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert_eq!(
        bytes.len() % 4,
        0,
        "f32 file length must be multiple of 4: {}",
        path.display()
    );
    bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

fn mean_roi(img: &[[f32; 3]], width: usize, roi: PatchRoi) -> [f64; 3] {
    let mut sum = [0.0f64; 3];
    let mut count = 0usize;
    for y in roi.y..roi.y + roi.h {
        for x in roi.x..roi.x + roi.w {
            let p = img[y * width + x];
            for c in 0..3 {
                sum[c] += f64::from(p[c]);
            }
            count += 1;
        }
    }
    assert!(count > 0, "empty patch ROI");
    sum.map(|s| s / count as f64)
}

fn skin_report(measured: Vec3, reference: Vec3) -> SkinPatchReport {
    let c_star = measured[1].hypot(measured[2]);
    let hue_lab_deg = measured[2]
        .atan2(measured[1])
        .to_degrees()
        .rem_euclid(360.0);
    SkinPatchReport {
        lab: measured,
        c_star,
        hue_lab_deg,
        de00: delta_e_2000(measured, reference),
    }
}

struct EvalCase<'a> {
    mosaic: &'a [f32],
    width: usize,
    height: usize,
    model: &'a CameraColorModel,
    rois: &'a [PatchRoi],
    ref_lab: &'a [Vec3],
    ref_y: &'a [f64],
    profile_id: &'a str,
    body: &'a str,
    illuminant: &'a str,
}

/// Chạy toàn chuỗi plan §3.11: demosaic HQ → WB từ ô 20–23 → N05+N06 (`profile_id`) → khớp phơi
/// sáng trên ô 19–24 → MT-0 → ΔE2000 trên 24 ô.
fn evaluate_colorchecker_case(c: &EvalCase<'_>) -> (CcReportRow, Vec<Vec3>) {
    let (width, height) = (c.width, c.height);
    assert_eq!(c.rois.len(), 24);
    assert_eq!(c.ref_lab.len(), 24);
    assert_eq!(c.ref_y.len(), 24);

    // 1. Demosaic settled (HQ-Bayer).
    let cfa = Cfa::Bayer([[0, 1], [1, 2]]);
    let norm = NormMosaic {
        data: c.mosaic,
        width: width as u32,
        height: height as u32,
        cfa: &cfa,
        wb_ref: [1.0; 3],
    };
    let demosaiced = hq_cpu(&norm).expect("hq_cpu demosaic");
    assert_eq!(demosaiced.len(), width * height);
    assert!(
        demosaiced
            .iter()
            .flatten()
            .all(|v| v.is_finite() && *v >= 0.0),
        "{}/{}: demosaic produced non-finite or negative pixel",
        c.body,
        c.illuminant
    );

    // 2. WB từ trung bình ô xám 20–23 (chỉ số 19..=22).
    let mut wb_sum = [0.0f64; 3];
    for &roi in &c.rois[WB_GREY_PATCHES] {
        let m = mean_roi(&demosaiced, width, roi);
        for ch in 0..3 {
            wb_sum[ch] += m[ch];
        }
    }
    assert!(wb_sum[0] > 0.0 && wb_sum[1] > 0.0 && wb_sum[2] > 0.0);
    let wb_as_shot = [
        (wb_sum[1] / wb_sum[0]) as f32,
        1.0f32,
        (wb_sum[1] / wb_sum[2]) as f32,
    ];

    // 3. N05+N06 (`color_base_px`) với profile được chọn (`camera_matrix` hoặc `vn_neutral` v0).
    let mut params = DevelopParams::defaults_for(SourceKind::Raw);
    c.profile_id.clone_into(&mut params.profile.id);
    let src = ColorBaseSource {
        model: *c.model,
        wb_as_shot: Some(wb_as_shot),
        base_ev: literaw_core::nodes::exposure::BaseEv::default(),
    };
    let uniform = src.resolve(&params).expect("ColorBaseSource::resolve");
    let working: Vec<[f32; 3]> = demosaiced
        .iter()
        .map(|&px| color_base_px(px, &uniform))
        .collect();
    assert!(
        working.iter().flatten().all(|v| v.is_finite()),
        "{}/{}: N05+N06 produced non-finite pixel",
        c.body,
        c.illuminant
    );

    // 4. Trung bình từng ô trong working space + khớp phơi sáng k trên ô 19–24 (chỉ số 18..=23).
    let work_patches: Vec<[f32; 3]> = c
        .rois
        .iter()
        .map(|&roi| mean_roi(&working, width, roi).map(|v| v as f32))
        .collect();
    let r2020_to_xyz = REC2020.rgb_to_xyz().expect("REC2020 rgb_to_xyz");
    let y_meas: Vec<f64> = work_patches[EXP_GREY_PATCHES]
        .iter()
        .map(|p| mat_vec(&r2020_to_xyz, p.map(f64::from))[1])
        .collect();
    let y_ref_grey = &c.ref_y[EXP_GREY_PATCHES];
    let k = fit_exposure(&y_meas, y_ref_grey).expect("fit_exposure");
    assert!(k.is_finite() && k > 0.0, "invalid exposure scale k={k}");

    // 5. MT-0 trên 24 ô.
    let mt0 = Mt0::new().expect("Mt0::new");
    let measured_lab: Vec<Vec3> = work_patches.iter().map(|&p| mt0.lab(p, k as f32)).collect();
    let stats = image_stats(&measured_lab, c.ref_lab, None);
    let patch_1_dark_skin = skin_report(measured_lab[0], c.ref_lab[0]);
    let patch_2_light_skin = skin_report(measured_lab[1], c.ref_lab[1]);

    let row = CcReportRow {
        body: c.body.to_owned(),
        illuminant: c.illuminant.to_owned(),
        profile: c.profile_id.to_owned(),
        stats,
        patch_1_dark_skin,
        patch_2_light_skin,
        pass_vn_neutral_gate: stats.mean <= GATE_VN_NEUTRAL_MEAN
            && stats.max <= GATE_VN_NEUTRAL_MAX,
        pass_camera_matrix_target: stats.mean <= TARGET_CAMERA_MATRIX_MEAN
            && stats.max <= TARGET_CAMERA_MATRIX_MAX,
    };
    (row, measured_lab)
}

fn format_markdown_report(rows: &[CcReportRow]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Body | Illuminant | Profile | ΔE00 mean | ΔE00 max | Skin 1 (hue°, C*, ΔE) | Skin 2 (hue°, C*, ΔE) | Gate (vn) | Target (cm) |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|");
    for r in rows {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {:.3} | {:.3} | {:.1}°, {:.1}, {:.2} | {:.1}°, {:.1}, {:.2} | {} | {} |",
            r.body,
            r.illuminant,
            r.profile,
            r.stats.mean,
            r.stats.max,
            r.patch_1_dark_skin.hue_lab_deg,
            r.patch_1_dark_skin.c_star,
            r.patch_1_dark_skin.de00,
            r.patch_2_light_skin.hue_lab_deg,
            r.patch_2_light_skin.c_star,
            r.patch_2_light_skin.de00,
            if r.pass_vn_neutral_gate {
                "PASS"
            } else {
                "FAIL"
            },
            if r.pass_camera_matrix_target {
                "PASS"
            } else {
                "FAIL"
            },
        );
    }
    out
}

fn build_camera_model(cam_meta: &Value, with_fm: bool) -> CameraColorModel {
    let dng = &cam_meta["dng"];
    let cm1 = parse_mat3(&dng["cm1"]);
    let cm2 = parse_mat3(&dng["cm2"]);
    let illum1 = dng["illum1_cct"].as_f64().expect("illum1_cct");
    let illum2 = dng["illum2_cct"].as_f64().expect("illum2_cct");
    let (fm1, fm2) = if with_fm {
        (Some(parse_mat3(&dng["fm1"])), Some(parse_mat3(&dng["fm2"])))
    } else {
        (None, None)
    };
    CameraColorModel::new(
        MatrixSource::DngTags,
        DngMatrices {
            cm: [Some(cm1), Some(cm2)],
            fm: [fm1, fm2],
            illum_cct: [Some(illum1), Some(illum2)],
        },
    )
    .expect("CameraColorModel::new")
}

// TC-GOLD-COLOR-001: SYN-CC gate (AC-P04-12, REQ-P04-18, plan §3.11).
// Luther camera: ΔE00 max ≤ 0.5; non-Luther Gauss (600/540/460 nm): ΔE00 mean ≤ 3.0;
// kiểm cả D65 & StdA, cả có FM và không FM, qua toàn chuỗi N04 HQ → WB ô 20–23 → N05+N06 → MT-0.
#[test]
fn tc_gold_color_001_syn_cc_gate() {
    let dir = syn_cc_dir();
    let manifest_text = fs::read_to_string(dir.join("manifest.json"))
        .expect("testdata/color/syn-cc/manifest.json must exist (run tools/cc-synth)");
    let manifest: Value = serde_json::from_str(&manifest_text).expect("parse syn-cc manifest");

    let width = manifest["width"].as_u64().expect("width") as usize;
    let height = manifest["height"].as_u64().expect("height") as usize;
    let rois = parse_rois(&manifest["patch_rois"]);

    let cameras = manifest["cameras"].as_object().expect("cameras");
    let cases = manifest["cases"].as_array().expect("cases");
    assert_eq!(
        cases.len(),
        4,
        "expected 2 cameras x 2 illuminants = 4 SYN-CC cases"
    );

    let mut luther_worst_max = 0.0f64;
    let mut nonluther_worst_mean = 0.0f64;

    for case in cases {
        let cam_id = case["camera"].as_str().expect("camera");
        let illum_id = case["illuminant"].as_str().expect("illuminant");
        let mosaic_file = case["mosaic_file"].as_str().expect("mosaic_file");
        let ref_lab = parse_vec3_list(&case["ref_lab_d50"]);
        let ref_y: Vec<f64> = case["ref_y_d50"]
            .as_array()
            .expect("ref_y_d50")
            .iter()
            .map(|v| v.as_f64().expect("y"))
            .collect();
        let mosaic = read_f32_le(&dir.join(mosaic_file));
        assert_eq!(mosaic.len(), width * height);

        let cam_meta = cameras.get(cam_id).expect("camera meta");
        for with_fm in [false, true] {
            let model = build_camera_model(cam_meta, with_fm);
            let label = format!("{cam_id}({})", if with_fm { "FM" } else { "CM" });
            let (row, _) = evaluate_colorchecker_case(&EvalCase {
                mosaic: &mosaic,
                width,
                height,
                model: &model,
                rois: &rois,
                ref_lab: &ref_lab,
                ref_y: &ref_y,
                profile_id: "camera_matrix",
                body: &label,
                illuminant: illum_id,
            });
            println!(
                "TC-GOLD-COLOR-001 {label} {illum_id}: mean={:.4} p95={:.4} max={:.4} | skin1_hue={:.1}° skin2_hue={:.1}°",
                row.stats.mean,
                row.stats.p95,
                row.stats.max,
                row.patch_1_dark_skin.hue_lab_deg,
                row.patch_2_light_skin.hue_lab_deg
            );
            if cam_id == "luther_cie1931" {
                luther_worst_max = luther_worst_max.max(row.stats.max);
                assert!(
                    row.stats.max <= GATE_LUTHER_MAX,
                    "Luther {label}/{illum_id}: ΔE00 max {:.4} > {GATE_LUTHER_MAX}",
                    row.stats.max
                );
            } else {
                nonluther_worst_mean = nonluther_worst_mean.max(row.stats.mean);
                assert!(
                    row.stats.mean <= GATE_NONLUTHER_MEAN,
                    "Non-Luther {label}/{illum_id}: ΔE00 mean {:.4} > {GATE_NONLUTHER_MEAN}",
                    row.stats.mean
                );
            }
        }
    }

    println!(
        "TC-GOLD-COLOR-001 SUMMARY: luther_max={luther_worst_max:.4} (<= {GATE_LUTHER_MAX}), nonluther_mean={nonluther_worst_mean:.4} (<= {GATE_NONLUTHER_MEAN})"
    );
}

// TC-GOLD-COLOR-002: CC-RAW khung báo cáo ở chế độ `report_only` cho tới khi có CC-RAW +
// `vn_neutral` v1 (IMP-COL-006). Kiểm báo cáo body × illuminant, ô da 1–2 (hue Lab, C*) và logic
// gate/target.
#[test]
fn tc_gold_color_002_cc_raw_report_only() {
    let dir = syn_cc_dir();
    let manifest_text = fs::read_to_string(dir.join("manifest.json"))
        .expect("testdata/color/syn-cc/manifest.json must exist");
    let manifest: Value = serde_json::from_str(&manifest_text).expect("parse syn-cc manifest");

    let width = manifest["width"].as_u64().expect("width") as usize;
    let height = manifest["height"].as_u64().expect("height") as usize;
    let rois = parse_rois(&manifest["patch_rois"]);
    let cameras = manifest["cameras"].as_object().expect("cameras");
    let cases = manifest["cases"].as_array().expect("cases");

    let cc_raw_manifest = repo_root().join("testdata/color/cc-raw/manifest.json");
    let report_only_mode = !cc_raw_manifest.exists();
    assert!(
        report_only_mode,
        "CC-RAW manifest appeared — switch TC-GOLD-COLOR-002 from report_only to gated mode"
    );

    let mut report_rows = Vec::new();
    for case in cases {
        let cam_id = case["camera"].as_str().expect("camera");
        let illum_id = case["illuminant"].as_str().expect("illuminant");
        let mosaic = read_f32_le(&dir.join(case["mosaic_file"].as_str().expect("mosaic_file")));
        let ref_lab = parse_vec3_list(&case["ref_lab_d50"]);
        let ref_y: Vec<f64> = case["ref_y_d50"]
            .as_array()
            .expect("ref_y_d50")
            .iter()
            .map(|v| v.as_f64().expect("y"))
            .collect();
        let model = build_camera_model(cameras.get(cam_id).expect("camera meta"), true);

        let (row_cm, lab_cm) = evaluate_colorchecker_case(&EvalCase {
            mosaic: &mosaic,
            width,
            height,
            model: &model,
            rois: &rois,
            ref_lab: &ref_lab,
            ref_y: &ref_y,
            profile_id: "camera_matrix",
            body: cam_id,
            illuminant: illum_id,
        });
        let (row_vn, lab_vn) = evaluate_colorchecker_case(&EvalCase {
            mosaic: &mosaic,
            width,
            height,
            model: &model,
            rois: &rois,
            ref_lab: &ref_lab,
            ref_y: &ref_y,
            profile_id: "vn_neutral",
            body: cam_id,
            illuminant: illum_id,
        });

        // `vn_neutral` v0 == `camera_matrix` (plan §3.6).
        assert_eq!(lab_cm, lab_vn, "vn_neutral v0 must match camera_matrix");

        for r in [&row_cm, &row_vn] {
            assert!(r.stats.mean.is_finite() && r.stats.max.is_finite());
            assert!(r.patch_1_dark_skin.lab.iter().all(|v| v.is_finite()));
            assert!(r.patch_2_light_skin.lab.iter().all(|v| v.is_finite()));
            assert!((0.0..360.0).contains(&r.patch_1_dark_skin.hue_lab_deg));
            assert!((0.0..360.0).contains(&r.patch_2_light_skin.hue_lab_deg));
            assert!(r.patch_1_dark_skin.c_star.is_finite() && r.patch_1_dark_skin.c_star > 0.0);
            assert!(r.patch_2_light_skin.c_star.is_finite() && r.patch_2_light_skin.c_star > 0.0);
        }

        report_rows.push(row_cm);
        report_rows.push(row_vn);
    }

    let md = format_markdown_report(&report_rows);
    println!("TC-GOLD-COLOR-002 (report_only — chờ CC-RAW + vn_neutral v1):\n{md}");
    assert!(md.contains("Skin 1 (hue°, C*, ΔE)"));
    assert!(md.contains("Skin 2 (hue°, C*, ΔE)"));
    assert!(md.contains("vn_neutral"));
    assert!(md.contains("camera_matrix"));

    // Tự kiểm logic gate/target trên bản ghi tổng hợp vượt ngưỡng.
    let failing = CcReportRow {
        body: "synthetic_fail".to_owned(),
        illuminant: "d65".to_owned(),
        profile: "vn_neutral".to_owned(),
        stats: DeStats {
            mean: 3.5,
            p95: 5.5,
            p99: 6.2,
            max: 6.5,
            count: 24,
        },
        patch_1_dark_skin: skin_report([38.0, 14.0, 15.0], [38.0, 14.0, 15.0]),
        patch_2_light_skin: skin_report([66.0, 18.0, 18.0], [66.0, 18.0, 18.0]),
        pass_vn_neutral_gate: 3.5 <= GATE_VN_NEUTRAL_MEAN && 6.5 <= GATE_VN_NEUTRAL_MAX,
        pass_camera_matrix_target: 3.5 <= TARGET_CAMERA_MATRIX_MEAN
            && 6.5 <= TARGET_CAMERA_MATRIX_MAX,
    };
    assert!(!failing.pass_vn_neutral_gate);
    assert!(failing.pass_camera_matrix_target);
}
