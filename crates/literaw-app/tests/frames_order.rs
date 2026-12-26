//! Frames to the `PreviewSink` (REQ-P11-23) and `dev_memory_stats` (REQ-P11-28).
#![allow(clippy::expect_used)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_app::ipc::commands::MemoryStats;
use literaw_app::ipc::events::check_event_size;
use literaw_app::session::edit_session::{RenderOutcome, render_step};
use literaw_app::session::frames::{
    DevPreviewFrame, FrameHandle, FrameRoi, FrameSender, FrameVariant, PreviewSink, SinkError,
};
use literaw_core::graph::{
    CacheBudget, MemoryNodeCache, Quality, RenderRequest, RenderScheduler, RequestKind, Roi,
};
use literaw_core::memory::{AtomicLedger, Category, MachineInfo, MemoryLedger, compute_budget};
use literaw_core::pyramid::level::GpuTier;

#[derive(Clone, Default)]
struct Sink {
    seen: Arc<Mutex<Vec<(u32, u32, bool)>>>,
    busy: Arc<Mutex<bool>>,
}

impl PreviewSink for Sink {
    fn present(&mut self, f: FrameHandle<'_>) -> Result<Option<u8>, SinkError> {
        if *self.busy.lock().expect("lock") {
            return Err(SinkError::Busy);
        }
        self.seen
            .lock()
            .expect("lock")
            .push((f.generation, f.params_version, f.is_final));
        Ok(Some(1))
    }
}

fn frame(generation: u32) -> FrameHandle<'static> {
    FrameHandle {
        session_id: "s",
        generation,
        variant: FrameVariant::After,
        roi: None,
        params_version: generation,
        level: 2,
        is_final: false,
        width: 1,
        height: 1,
        stride: 4,
        dirty: None,
        pixels: &[0; 4],
    }
}

// TC-INT-PYR-010: an older generation is dropped; tiles of the same one pass; a busy sink does
// not advance the generation and emits nothing.
#[test]
fn stale_generations_are_dropped() {
    let sink = Sink::default();
    let mut events = Vec::new();
    let mut sender = FrameSender::new(sink.clone(), |e| events.push(e));
    assert!(sender.send(frame(2)).expect("sent"));
    assert!(!sender.send(frame(1)).expect("dropped"));
    assert!(sender.send(frame(2)).expect("same generation"));
    *sink.busy.lock().expect("lock") = true;
    assert_eq!(sender.send(frame(5)), Err(SinkError::Busy));
    *sink.busy.lock().expect("lock") = false;
    assert!(sender.send(frame(3)).expect("sent"));
    let gens: Vec<u32> = sink
        .seen
        .lock()
        .expect("lock")
        .iter()
        .map(|f| f.0)
        .collect();
    assert_eq!(gens, [2, 2, 3]);
    assert_eq!(events.len(), 3);
}

// TC-INT-PYR-010, CHG-0044: both variants share one `gen` counter, but only a newer frame of the
// same variant makes a frame stale.
#[test]
fn interleaved_variants_drop_stale_frames_separately() {
    use FrameVariant::{After, Before};
    let sink = Sink::default();
    let mut events = Vec::new();
    let mut sender = FrameSender::new(sink.clone(), |e| events.push(e));
    let mut send = |generation, variant| {
        let mut f = frame(generation);
        f.variant = variant;
        sender.send(f)
    };
    for (generation, variant, sent) in [
        (1, After, true),
        (4, Before, true),
        (3, After, true),   // older than the Before frame only
        (2, After, false),  // older than After 3
        (3, Before, false), // older than Before 4
        (5, After, true),
        (4, Before, true), // another tile of the same frame
        (6, Before, true),
    ] {
        let out = send(generation, variant).expect("sink");
        assert_eq!(out, sent, "{variant:?} {generation}");
    }
    // A frame the sink refused does not make older ones stale.
    *sink.busy.lock().expect("lock") = true;
    assert_eq!(send(9, Before), Err(SinkError::Busy));
    *sink.busy.lock().expect("lock") = false;
    assert!(send(7, After).expect("sent"));
    assert!(send(8, Before).expect("sent"));

    let got: Vec<_> = events.iter().map(|e| (e.generation, e.variant)).collect();
    let want = [
        (1, After),
        (4, Before),
        (3, After),
        (5, After),
        (4, Before),
        (6, Before),
        (7, After),
        (8, Before),
    ];
    assert_eq!(got, want);
}

// CHG-0044: wire form of `variant` and `roi`; a payload without them is an After frame of the
// whole image.
#[test]
fn event_carries_variant_and_roi() {
    let mut events = Vec::new();
    let mut sender = FrameSender::new(Sink::default(), |e| events.push(e));
    sender.send(frame(1)).expect("sent");
    let mut part = frame(2);
    part.variant = FrameVariant::Before;
    part.roi = Some(FrameRoi {
        x: 8,
        y: 4,
        w: 64,
        h: 32,
    });
    sender.send(part).expect("sent");

    let mut whole = serde_json::to_value(&events[0]).expect("json");
    assert_eq!(whole["variant"], "after");
    assert!(whole.get("roi").is_none());
    whole.as_object_mut().expect("object").remove("variant");
    let old: DevPreviewFrame = serde_json::from_value(whole).expect("old payload");
    assert_eq!(old, events[0]);

    let part = serde_json::to_value(&events[1]).expect("json");
    assert_eq!(part["variant"], "before");
    let roi = serde_json::json!({"x": 8, "y": 4, "w": 64, "h": 32});
    assert_eq!(part["roi"], roi);
}

// TC-INT-PYR-010: 50 quick patches through the scheduler: no generation goes back, the last
// frame is final with the latest paramsVersion, the event carries the level of its frame.
#[test]
fn fifty_patches_end_with_the_latest_final_frame() {
    let sink = Sink::default();
    let events = Arc::new(Mutex::new(Vec::<DevPreviewFrame>::new()));
    let seen = Arc::clone(&events);
    let mut sender = FrameSender::new(sink.clone(), move |e| seen.lock().expect("lock").push(e));
    let scheduler = RenderScheduler::new();
    let t0 = Instant::now();
    let mut step = |now| {
        render_step(
            "s",
            &scheduler,
            now,
            Duration::ZERO,
            |job| {
                let mut f = frame(u32::try_from(job.generation).expect("small"));
                f.params_version = job.req.rev;
                f.level = job.req.level;
                f.is_final = job.req.quality == Quality::Settled;
                sender.send(f).expect("sent");
                Ok(RenderOutcome::default())
            },
            |_| {},
        )
        .expect("render");
    };
    for rev in 1..=50 {
        scheduler.on_patch(
            RenderRequest {
                kind: RequestKind::Render,
                session_id: "s".into(),
                rev,
                roi: Roi {
                    x: 0,
                    y: 0,
                    w: 64,
                    h: 64,
                },
                level: 2,
                quality: Quality::Settled,
                first_dirty: None,
            },
            t0,
        );
        // The render thread only keeps up with every third patch.
        if rev % 3 == 0 {
            step(t0);
        }
    }
    step(t0);
    step(t0 + Duration::from_secs(1));

    let seen = sink.seen.lock().expect("lock");
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0));
    let last = seen.last().expect("frame");
    assert_eq!((last.1, last.2), (50, true));
    let events = events.lock().expect("lock");
    assert_eq!(events.len(), seen.len());
    assert_eq!(
        events[0].level, 3,
        "interactive frames are one level coarser"
    );
    let last = events.last().expect("event");
    assert_eq!((last.level, last.is_final, last.version), (2, true, 50));
    check_event_size(last).expect("within 16 KB");
    let wire = serde_json::to_value(last).expect("json");
    for key in [
        "sessionId",
        "gen",
        "slot",
        "w",
        "h",
        "version",
        "level",
        "final",
    ] {
        assert!(wire.get(key).is_some(), "{key}");
    }
}

// TC-INT-PYR-012: `dev_memory_stats` reports MiB per category and holds no path, even when a
// reservation was made under one.
#[test]
fn memory_stats_have_no_paths() {
    let machine = MachineInfo {
        ram_total: 16 << 30,
        ram_available: 8 << 30,
        vram_dedicated: 4 << 30,
        uma: false,
        tier: GpuTier::B,
        ai_resident_vram: 0,
    };
    let budget = compute_budget(&machine, 24.0, 2);
    let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
        gpu_bytes: budget.vram_preview,
        cpu_bytes: budget.node_cache_cpu,
    }));
    let ledger = AtomicLedger::new(&budget, cache);
    let _held = ledger
        .reserve("/home/u/anh/IMG_1.cr3", Category::Pyramid, 3 << 20, false)
        .expect("fits");
    let stats = MemoryStats::from(ledger.snapshot());
    assert_eq!(
        serde_json::to_string(&stats).expect("json"),
        r#"{"ramUsedMb":3,"vramUsedMb":0,"byCategory":[{"category":"pyramid","mb":3,"gpu":false}],"degradeStep":0}"#
    );
}
