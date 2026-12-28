//! TC-PERF-PYR-005 (REQ-P11-19, AC-P11-16): `export.render` of a synthetic 24 and 61 MP image, 8-bit,
//! median of 5 runs after a warm-up. Budgets: SPEC-P11 §5 (0.9 / 2.3 s dGPU, 2.5 / 6.5 s Iris Xe).
//! No wgpu adapter: prints `SKIP`.
// shortcut: only N01, N04 (RCD), N17 and N18 run, on a synthetic mosaic; use real RAW files and the
// "Cưới sáng" preset once the GPU graph N01…N16 is assembled.

#![allow(clippy::unwrap_used)]

#[path = "../tests/export_util/mod.rs"]
mod export_util;

use export_util::{MosaicSource, gpu, identity};
use literaw_color::icc::TargetKind;
use literaw_core::export::{ExportRender, RowInfo, RowSink, SinkErr, TileExporter};
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use tokio_util::sync::CancellationToken;

struct Discard;

impl RowSink for Discard {
    fn begin(&mut self, _: RowInfo) -> Result<(), SinkErr> {
        Ok(())
    }
    fn push_band(&mut self, _: u32, _: u32, rows: &[u8]) -> Result<(), SinkErr> {
        std::hint::black_box(rows);
        Ok(())
    }
    fn restart(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn finish(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn abort(&mut self) {}
}

fn main() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-PERF-PYR-005: no adapter");
        return;
    };
    let target = OutputTarget {
        kind: TargetKind::Srgb,
        icc_hash: None,
        bits: BitDepth::U8,
        dither: true,
    };
    let output = OutputTransform::new(target, None).unwrap();
    let exporter = TileExporter::new(&device, &queue);
    let never = CancellationToken::new();
    for (name, size) in [("24MP", (6000, 4000)), ("61MP", (9504, 6336))] {
        let map = identity(size);
        let mut source = MosaicSource::new(&device, size);
        let req = ExportRender {
            session: "bench",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: 126,
            heal_ops: &[],
            post: None,
            tile: 1024,
        };
        let mut run = || {
            exporter
                .export(&req, &mut source, &mut Discard, &never, &|_, _| {})
                .unwrap()
        };
        run();
        let mut stats = [(); 5].map(|()| run());
        stats.sort_by_key(|s| s.render_ms);
        println!("TC-PERF-PYR-005 {name}: median {:?}", stats[2]);
    }
}
