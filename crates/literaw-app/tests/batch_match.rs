//! SPEC-U08 CPU matching and the existing batch write/undo path.
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use literaw_app::batch::{BatchHistory, BatchTarget, MatchProxy, SkipReason, match_plan};
use literaw_app::ipc::version::SessionRegistry;
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::measure::{Mt0, delta_e_2000};
use literaw_color::primaries::REC2020;
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::nodes::wb::multipliers_from_temp_tint;
use literaw_core::params::{DevelopParams, SourceKind, WbMode};
use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, SidecarWriter, SourceInfo, load, sidecar_path};
use literaw_raw::{Cfa, ColorData, RawImage};
use proptest::prelude::*;

fn fixture(temp: f64, sample: impl Fn(u32, u32, usize, [f32; 3]) -> f32) -> MatchProxy {
    let cm = REC2020.xyz_to_rgb().unwrap();
    let model =
        CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm)).unwrap();
    let wb = multipliers_from_temp_tint(&model, temp, 0.0);
    let cfa = Cfa::Bayer([[0, 1], [1, 2]]);
    let (width, height) = (288, 240);
    let mosaic = (0..height)
        .flat_map(|y| {
            let cfa = &cfa;
            let sample = &sample;
            (0..width).map(move |x| {
                let c = usize::from(cfa.color_at(y, x));
                (sample(x / 2, y / 2, c, wb) * 65535.0).round() as u16
            })
        })
        .collect::<Vec<_>>();
    let raw = RawImage {
        mosaic: Arc::from(mosaic),
        width,
        height,
        bits_per_sample: 16,
        cfa,
        color: ColorData {
            black_per_cfa: vec![0.0; 4],
            white: 65535.0,
            wb_as_shot: wb,
            cam_xyz: cm.map(|row| row.map(|v| v as f32)),
            dng: None,
            baseline_exposure_ev: 0.0,
        },
        orientation: 1,
        partial: false,
        meta: None,
        decoder: "synthetic",
    };
    MatchProxy::from_raw(
        &raw,
        ColorBaseSource {
            model,
            wb_as_shot: Some(wb),
            base_ev: BaseEv::default(),
        },
    )
    .unwrap()
}

fn scene(temp: f64, gain: f32) -> MatchProxy {
    fixture(temp, |x, y, c, wb| {
        // Same scene with a broad brightness distribution and different illuminants/exposures.
        let level = 0.025 + 0.065 * f32::from(((x * 13 + y * 17) % 101) as u16) / 100.0;
        level * gain / wb[c]
    })
}

// TC-UNIT-BAT-007: the solved correction increases monotonically with reference exposure.
proptest! {
    #[test]
    fn exposure_is_monotonic(a in -200i16..=200, b in -200i16..=200) {
        let proxy = scene(5500.0, 1.0);
        let params = DevelopParams::default();
        let solve = |ev| {
            let mut reference = params.clone();
            reference.exposure.ev = f32::from(ev) / 100.0;
            let reference = proxy.reference(&reference).unwrap();
            match_plan(&reference, &proxy, &params, true, false).unwrap().ev.unwrap()
        };
        let lo = a.min(b);
        let hi = a.max(b);
        let solved_lo = solve(lo);
        let solved_hi = solve(hi);
        prop_assert!(solved_lo <= solved_hi);
        prop_assert_eq!(solved_lo.to_bits(), (f32::from(lo) / 100.0).to_bits());
        prop_assert_eq!(solved_hi.to_bits(), (f32::from(hi) / 100.0).to_bits());
    }
}

// TC-UNIT-BAT-007: discard both 5% tails before computing the Gaussian-weighted mean.
#[test]
fn trimmed_lightness_favors_the_center() {
    let p = DevelopParams::default();
    let measure = |sample: fn(u32) -> f32| {
        fixture(5500.0, |_, y, c, wb| sample(y) / wb[c])
            .reference(&p)
            .unwrap()
            .mean_lstar
    };
    let uniform = measure(|_| 0.12);
    let tails = measure(|y| {
        if y < 6 {
            0.04
        } else if y >= 114 {
            0.24
        } else {
            0.12
        }
    });
    assert!((uniform - tails).abs() < 0.01);
    let center = measure(|y| if (30..90).contains(&y) { 0.18 } else { 0.06 });
    let edges = measure(|y| if (30..90).contains(&y) { 0.06 } else { 0.18 });
    assert!(center > edges + 4.0);
}

fn solve_scene(workers: usize, params: &DevelopParams) -> Vec<(u32, u16, i16)> {
    let mut reference_params = params.clone();
    reference_params.wb.mode = WbMode::Custom;
    reference_params.wb.temp_k = 6000;
    let reference = scene(5500.0, 1.0).reference(&reference_params).unwrap();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                let reference = &reference;
                scope.spawn(move || {
                    (worker..20)
                        .step_by(workers)
                        .map(|i| {
                            let proxy = scene(
                                3500.0 + 4000.0 * f64::from(i as u16) / 19.0,
                                (f32::from(i as u16) * 4.0 / 19.0 - 2.0).exp2(),
                            );
                            let plan = match_plan(reference, &proxy, params, true, true).unwrap();
                            let mut after = params.clone();
                            after.exposure.ev = plan.ev.unwrap();
                            after.wb = plan.wb.unwrap();
                            let measured = proxy.reference(&after).unwrap();
                            let dl = (reference.mean_lstar - measured.mean_lstar).abs();
                            let mt1 = Mt0::new().unwrap();
                            let de = delta_e_2000(
                                mt1.mt1(reference.rendered_neutral),
                                mt1.mt1(measured.rendered_neutral),
                            );
                            (
                                i,
                                (after.exposure.ev.to_bits(), after.wb.temp_k, after.wb.tint),
                                dl,
                                de,
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut rows: Vec<_> = handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect();
        rows.sort_unstable_by_key(|row| row.0);
        let (dl, de) = rows.iter().fold((0.0f64, 0.0f64), |(dl, de), row| {
            (dl.max(row.2), de.max(row.3))
        });
        println!(
            "TC-INT-BAT-014: 20 synthetic RAW, {workers} workers, max Δmean L*={dl:.4}, max ΔE00={de:.4}"
        );
        assert!(dl <= 2.0 && de <= 2.0);
        rows.into_iter().map(|row| row.1).collect()
    })
}

// TC-UNIT-BAT-007 / TC-INT-BAT-014: compare absolute EV/temp/tint bit for bit.
#[test]
fn wb_then_exposure_matches_twenty_raws_bit_identically() {
    let params = DevelopParams::default();
    assert_eq!(solve_scene(1, &params), solve_scene(8, &params));
}

fn sidecar_fixture(dir: &Path, i: usize, initial: &DevelopParams) -> (BatchTarget, Vec<u8>) {
    let filename = format!("{i}.dng");
    let image = dir.join(&filename);
    fs::write(&image, [0]).unwrap();
    let source = SourceInfo {
        filename,
        size: 1,
        fast_hash: format!("{i:016x}"),
        kind: SourceKind::Raw,
        camera: None,
        orientation: None,
        extra: serde_json::Map::default(),
    };
    let sidecar = sidecar_path(&image);
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version": SIDECAR_SCHEMA_VERSION, "process_version": 1,
        "source": source, "params": initial.to_sparse_json(SourceKind::Raw)
    }))
    .unwrap();
    fs::write(&sidecar, &bytes).unwrap();
    let target = BatchTarget {
        image_id: format!("i{i:032x}"),
        image,
        source,
        same_orientation: true,
    };
    (target, bytes)
}

// TC-INT-BAT-015: clipped, >3 EV and monochrome inputs leave their sidecars byte-identical.
#[test]
fn skips_leave_sidecars_untouched_and_applied_image_undoes() {
    let params = DevelopParams::default();
    let normal = scene(5500.0, 1.0);
    let reference = normal.reference(&params).unwrap();
    let clipped = fixture(
        5500.0,
        |x, _, c, _| if x < 65 && c == 0 { 1.0 } else { 0.1 },
    );
    let dark = scene(5500.0, 0.0625);
    let mono = fixture(5500.0, |_, _, c, _| [0.6, 0.02, 0.01][c]);
    assert_eq!(clipped.reference(&params).unwrap_err(), SkipReason::Clipped);
    assert_eq!(mono.reference(&params).unwrap_err(), SkipReason::NoNeutral);

    let dir = tempfile::tempdir().unwrap();
    let writer = SidecarWriter::new(Arc::new(|| Duration::ZERO));
    let sessions = SessionRegistry::default();
    let mut history = BatchHistory::default();
    let batch_id = "j_0123456789abcdef";
    let mut applied = None;
    let mut initial = params.clone();
    initial.exposure.ev = 0.5;
    initial.tone.contrast = 12;
    for (i, (proxy, expected)) in [
        (clipped, Some(SkipReason::Clipped)),
        (dark, Some(SkipReason::Extreme)),
        (mono, Some(SkipReason::NoNeutral)),
        (normal, None),
    ]
    .into_iter()
    .enumerate()
    {
        let (target, bytes) = sidecar_fixture(dir.path(), i, &initial);
        let sidecar = sidecar_path(&target.image);
        let result = match_plan(&reference, &proxy, &initial, true, true);
        if let Some(reason) = expected {
            assert_eq!(result.unwrap_err(), reason);
            assert_eq!(fs::read(&sidecar).unwrap(), bytes);
        } else {
            let clipboard = result.unwrap().clipboard("reference".into());
            let report = history.apply_sync(
                &writer,
                &sessions,
                batch_id,
                &clipboard,
                &clipboard.groups,
                std::slice::from_ref(&target),
            );
            assert_eq!(
                (report.ok, report.skipped_count, report.failed_count),
                (1, 0, 0)
            );
            let doc = load(&sidecar, &target.source.fast_hash, target.source.size)
                .unwrap()
                .unwrap()
                .doc;
            assert_eq!(doc.history.entries.len(), 1);
            let entry = &doc.history.entries[0];
            assert_eq!(entry.label_key, "common.history.paste_settings");
            assert_eq!(entry.batch_id.as_deref(), Some(batch_id));
            let mut other = doc.params;
            other.wb = initial.wb.clone();
            other.exposure.ev = initial.exposure.ev;
            assert_eq!(
                other.to_sparse_json(SourceKind::Raw),
                initial.to_sparse_json(SourceKind::Raw)
            );
            applied = Some(target);
        }
    }
    let target = applied.unwrap();
    let report = history
        .undo(&writer, &sessions, batch_id, |_| Some(target.clone()))
        .unwrap();
    assert_eq!(report.ok, 1);
    let restored = load(
        &sidecar_path(&target.image),
        &target.source.fast_hash,
        target.source.size,
    )
    .unwrap()
    .unwrap()
    .doc
    .params;
    assert_eq!(
        restored.to_sparse_json(SourceKind::Raw),
        initial.to_sparse_json(SourceKind::Raw)
    );
}
