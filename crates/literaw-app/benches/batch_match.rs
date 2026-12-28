//! TC-PERF-BAT-006 — 200 CPU proxy decodes and exposure/WB plans.

#[path = "../../literaw-raw/tests/common/mod.rs"]
mod fixture;

use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Instant;

use literaw_app::batch::{MatchProxy, match_plan};
use literaw_color::dng::{
    CameraColorModel, DngMatrices, MatrixCandidates, MatrixSource, illuminant_cct,
};
use literaw_color::measure::{Mt0, delta_e_2000};
use literaw_color::primaries::REC2020;
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::params::DevelopParams;
use literaw_raw::{DecodeOptions, LibRawDecoder, RawDecoder, RawSource};
use tokio_util::sync::CancellationToken;

fn synthetic_dng() -> Vec<u8> {
    let (width, height) = (6000u32, 4000u32);
    let mut dng = fixture::dng(1, &[]);
    let count = u16::from_le_bytes([dng[8], dng[9]]);
    let mut strip = 0;
    for field in dng[10..].chunks_exact_mut(12).take(usize::from(count)) {
        let tag = u16::from_le_bytes([field[0], field[1]]);
        let value = match tag {
            256 => width,
            257 | 278 => height,
            279 => width * height * 2,
            273 => {
                strip = u32::from_le_bytes([field[8], field[9], field[10], field[11]]) as usize;
                continue;
            }
            _ => continue,
        };
        field[8..12].copy_from_slice(&value.to_le_bytes());
    }
    dng.truncate(strip);
    for y in 0..height {
        for x in 0..width {
            let level =
                1500u16 + u16::try_from((x / 2 * 13 + y / 2 * 17) % 8000).unwrap_or_default();
            dng.extend_from_slice(&level.to_le_bytes());
        }
    }
    dng
}

type BenchResult<T> = Result<T, Box<dyn std::error::Error>>;

fn read(path: &Path, synthetic: bool) -> BenchResult<MatchProxy> {
    let options = DecodeOptions {
        with_meta: false,
        ..DecodeOptions::default()
    };
    let cancel = CancellationToken::new();
    let src = RawSource::open(path, &options.limits, &cancel)?;
    let raw = LibRawDecoder.decode(&src, &options, &cancel)?;
    let matrix = |m: [[f32; 3]; 3]| m.map(|row| row.map(f64::from));
    let model = if synthetic {
        assert_eq!(raw.width * raw.height, 24_000_000);
        CameraColorModel::new(
            MatrixSource::LibRawCamXyz,
            DngMatrices::from_libraw(REC2020.xyz_to_rgb()?),
        )?
    } else {
        CameraColorModel::resolve(&MatrixCandidates {
            dcp: None,
            dng: raw.color.dng.as_ref().map(|dng| DngMatrices {
                cm: dng.color_matrix.map(|m| m.map(matrix)),
                fm: dng.forward_matrix.map(|m| m.map(matrix)),
                illum_cct: dng.illuminants.map(illuminant_cct),
            }),
            libraw_cam_xyz: Some(matrix(raw.color.cam_xyz)),
        })?
    };
    Ok(MatchProxy::from_raw(
        &raw,
        ColorBaseSource {
            model,
            wb_as_shot: Some(if synthetic {
                [1.0; 3]
            } else {
                raw.color.wb_as_shot
            }),
            base_ev: BaseEv::from_sources(raw.color.baseline_exposure_ev, None, None),
        },
    )?)
}

// Manifests list one RAW path per line, relative to the manifest, with the reference first.
fn manifest(var: &str) -> BenchResult<Option<Vec<PathBuf>>> {
    let Some(path) = std::env::var_os(var).map(PathBuf::from) else {
        return Ok(None);
    };
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    Ok(Some(
        fs::read_to_string(&path)?
            .lines()
            .map(|p| base.join(p))
            .collect(),
    ))
}

fn main() -> BenchResult<()> {
    let params = DevelopParams::default();
    if let Some(paths) = manifest("LITERAW_BATCH_MATCH_20")? {
        assert_eq!(paths.len(), 20);
        let reference = read(&paths[0], false)?
            .reference(&params)
            .map_err(|reason| format!("invalid reference: {reason:?}"))?;
        let mt = Mt0::new()?;
        let mut applied = 0;
        for path in &paths[1..] {
            let proxy = read(path, false)?;
            let Ok(plan) = match_plan(&reference, &proxy, &params, true, true) else {
                continue;
            };
            applied += 1;
            let mut next = params.clone();
            next.exposure.ev = plan.ev.ok_or("missing EV result")?;
            next.wb = plan.wb.ok_or("missing WB result")?;
            let measured = proxy
                .reference(&next)
                .map_err(|reason| format!("invalid matched target: {reason:?}"))?;
            let dl = (reference.mean_lstar - measured.mean_lstar).abs();
            let de = delta_e_2000(
                mt.mt1(reference.rendered_neutral),
                mt.mt1(measured.rendered_neutral),
            );
            println!("TC-INT-BAT-014: Δmean L*={dl:.4}, ΔE00={de:.4}");
            assert!(dl <= 2.0 && de <= 2.0);
        }
        assert!(applied > 0, "no targets matched");
        println!("TC-INT-BAT-014: {applied} matched RAWs");
        return Ok(());
    }

    let dir = tempfile::tempdir()?;
    let inputs = manifest("LITERAW_BATCH_200")?;
    let synthetic = inputs.is_none();
    let paths = if let Some(paths) = inputs {
        paths
    } else {
        let path = dir.path().join("synthetic-24mp.dng");
        fs::write(&path, synthetic_dng())?;
        vec![path; 200]
    };
    assert_eq!(paths.len(), 200);
    // Each worker holds one RAW and one proxy at a time.
    for workers in [1, 4] {
        let start = Instant::now();
        let reference = read(&paths[0], synthetic)?
            .reference(&params)
            .map_err(|reason| format!("invalid reference: {reason:?}"))?;
        let matched = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|worker| {
                    let (reference, params, targets) = (&reference, &params, &paths[1..]);
                    scope.spawn(move || {
                        let mut matched = 0;
                        for path in targets.iter().skip(worker).step_by(workers) {
                            let proxy = read(path, synthetic).map_err(|e| e.to_string())?;
                            if black_box(match_plan(reference, &proxy, params, true, true)).is_ok()
                            {
                                matched += 1;
                            }
                        }
                        Ok::<_, String>(matched)
                    })
                })
                .collect();
            handles.into_iter().try_fold(0, |sum, handle| {
                Ok::<_, String>(sum + handle.join().map_err(|_| "worker panicked")??)
            })
        })?;
        let elapsed = start.elapsed().as_secs_f64();
        println!(
            "TC-PERF-BAT-006: 200 RAW decodes and plans, {workers} workers ({matched} matched; synthetic={synthetic}): {elapsed:.3} s"
        );
        assert!(matched > 0);
        if synthetic {
            assert_eq!(matched, 199);
        }
    }
    Ok(())
}
