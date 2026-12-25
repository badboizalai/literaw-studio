//! Release benchmark for the sidecar I/O portion of SPEC-U08 AC-U08-03.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use literaw_app::batch::{BatchTarget, CopyGroup, SettingsClipboard, apply_sync};
use literaw_app::ipc::version::SessionRegistry;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, SidecarWriter, SourceInfo, sidecar_path};
use serde_json::json;

fn images(dir: &Path) -> Vec<BatchTarget> {
    (0..200)
        .map(|n| {
            let filename = format!("{n}.dng");
            let image = dir.join(&filename);
            fs::write(&image, b"RAW stub").unwrap();
            let source = SourceInfo {
                filename,
                size: 8,
                fast_hash: format!("{n:016x}"),
                kind: SourceKind::Raw,
                camera: None,
                orientation: Some(1),
                extra: serde_json::Map::default(),
            };
            fs::write(
                sidecar_path(&image),
                serde_json::to_vec(&json!({
                    "schema_version": SIDECAR_SCHEMA_VERSION, "process_version": 1,
                    "source": source, "params": {"exposure": {"ev": -0.5}}
                }))
                .unwrap(),
            )
            .unwrap();
            BatchTarget {
                image_id: format!("i{n:032x}"),
                image,
                source,
                same_orientation: true,
            }
        })
        .collect()
}

// TC-PERF-BAT-001: five independent 200-sidecar syncs using the default groups.
fn main() {
    let groups = [
        CopyGroup::Tone,
        CopyGroup::Color,
        CopyGroup::Look,
        CopyGroup::Detail,
        CopyGroup::Effects,
        CopyGroup::Wb,
        CopyGroup::Optics,
    ];
    let mut params = DevelopParams::defaults_for(SourceKind::Raw);
    params.exposure.ev = 1.5;
    let (clip, _) = SettingsClipboard::copy("source".into(), &params, &groups).unwrap();
    let mut samples = [Duration::ZERO; 5];
    for sample in &mut samples {
        let dir = tempfile::tempdir_in(".").unwrap();
        let targets = images(dir.path());
        let writer = SidecarWriter::new(Arc::new(|| Duration::ZERO));
        let sessions = SessionRegistry::default();
        let started = Instant::now();
        let report = apply_sync(
            &writer,
            &sessions,
            "j_0123456789abcdef",
            &clip,
            &groups,
            &targets,
        );
        *sample = started.elapsed();
        assert_eq!(
            (report.ok, report.skipped_count, report.failed_count),
            (200, 0, 0)
        );
        for target in &targets {
            let bytes = fs::read(sidecar_path(&target.image)).unwrap();
            let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(doc["meta"]["last_batch_id"], "j_0123456789abcdef");
        }
    }
    samples.sort_unstable();
    let p95 = samples[4];
    println!("TC-PERF-BAT-001: ok=200 per run; samples={samples:?}; p95={p95:?}");
    assert!(p95 < Duration::from_secs(3));
}
