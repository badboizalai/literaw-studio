#![allow(clippy::expect_used)]
//! Integration tests for SPEC-F02 Rust harness:
//! - TC-INT-SPKPRV-005: simulated GPU device-lost does not crash, logs event, recovers, and marks
//!   run validity according to the 1% error-drop rule (REQ-F02-10, AC-F02-08).
//! - GPU synthetic pattern bit-exactness vs CPU reference via 3-slot readback ring.
//! - Coalescing render scheduler (always renders latest `gen`, monotonic order).
//! - `tracing` render/readback span capture exported to JSON.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Serializes GPU integration tests in-process: Mesa lavapipe's LLVM JIT is not
/// safe under concurrent `VkDevice` create/destroy, and GPU tests should not contend.
static GPU_TEST_LOCK: Mutex<()> = Mutex::new(());

fn lock_gpu() -> std::sync::MutexGuard<'static, ()> {
    GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

use spike_preview_sink::barcode::{
    BarcodeConfig, checksum_region_fnv1a, decode_barcode_bottom_rgba, decode_barcode_rgba,
    render_reference_pattern_cpu,
};
use spike_preview_sink::renderer::{RendererConfig, WgpuBackendChoice};
use spike_preview_sink::scheduler::{FrameRequest, RenderScheduler, SchedulerConfig};
use spike_preview_sink::sink::{
    FrameHandle, FramePixels, PreviewSink, SinkCaps, SinkError, SinkKind,
};
use spike_preview_sink::telemetry::SpanRecorder;

type CapturedFrame = (u32, u32, u32, Vec<u8>);

struct CaptureSink {
    presented_gens: Arc<Mutex<Vec<u32>>>,
    decoded_barcodes: Arc<Mutex<Vec<(u32, u32)>>>,
    last_tight_pixels: Arc<Mutex<Option<CapturedFrame>>>,
    barcode_cfg: BarcodeConfig,
}

impl CaptureSink {
    fn new(barcode_cfg: BarcodeConfig) -> (Self, CaptureHandles) {
        let presented_gens = Arc::new(Mutex::new(Vec::new()));
        let decoded_barcodes = Arc::new(Mutex::new(Vec::new()));
        let last_tight_pixels = Arc::new(Mutex::new(None));
        let handles = CaptureHandles {
            presented_gens: Arc::clone(&presented_gens),
            decoded_barcodes: Arc::clone(&decoded_barcodes),
            last_tight_pixels: Arc::clone(&last_tight_pixels),
        };
        (
            Self {
                presented_gens,
                decoded_barcodes,
                last_tight_pixels,
                barcode_cfg,
            },
            handles,
        )
    }
}

struct CaptureHandles {
    presented_gens: Arc<Mutex<Vec<u32>>>,
    decoded_barcodes: Arc<Mutex<Vec<(u32, u32)>>>,
    last_tight_pixels: Arc<Mutex<Option<CapturedFrame>>>,
}

impl PreviewSink for CaptureSink {
    fn caps(&self) -> SinkCaps {
        SinkCaps {
            kind: SinkKind::ChannelRaw,
            max_w: 3840,
            max_h: 2160,
            zero_copy_gpu: false,
            bit_exact: true,
        }
    }

    fn present(&mut self, frame: FrameHandle<'_>) -> Result<(), SinkError> {
        let FramePixels::CpuRgba8(bytes) = frame.pixels else {
            return Err(SinkError::Unsupported("expected CPU RGBA8 pixels"));
        };
        let top = decode_barcode_rgba(
            bytes,
            frame.width,
            frame.height,
            frame.stride,
            self.barcode_cfg,
        )
        .map_err(|e| SinkError::Io(e.to_string()))?;
        let bottom = decode_barcode_bottom_rgba(
            bytes,
            frame.width,
            frame.height,
            frame.stride,
            self.barcode_cfg,
        )
        .map_err(|e| SinkError::Io(e.to_string()))?;

        // Strip row padding for bit-exact comparison on the last frame.
        let row_bytes = (frame.width * 4) as usize;
        let mut tight = Vec::with_capacity(row_bytes * frame.height as usize);
        for y in 0..frame.height as usize {
            let start = y * frame.stride as usize;
            tight.extend_from_slice(&bytes[start..start + row_bytes]);
        }

        if let Ok(mut gens) = self.presented_gens.lock() {
            gens.push(frame.frame_gen);
        }
        if let Ok(mut dec) = self.decoded_barcodes.lock() {
            dec.push((top, bottom));
        }
        if let Ok(mut last) = self.last_tight_pixels.lock() {
            *last = Some((frame.frame_gen, frame.width, frame.height, tight));
        }
        Ok(())
    }

    fn release(&mut self, _slot: u8) {}

    fn resize(&mut self, _width: u32, _height: u32) -> Result<(), SinkError> {
        Ok(())
    }
}

fn test_renderer_config(width: u32, height: u32, device_lost_at: Option<u32>) -> RendererConfig {
    RendererConfig {
        width,
        height,
        backend: WgpuBackendChoice::Auto,
        adapter_filter: None,
        gpu_load_ms: 0.0,
        gpu_load_pixels: 64 * 64,
        barcode: BarcodeConfig::default(),
        device_lost_at,
    }
}

// TC-INT-SPKPRV-005
#[test]
fn tc_int_spkprv_005_device_lost_does_not_crash_and_marks_invalid_over_1pct() {
    let _gpu = lock_gpu();
    let barcode = BarcodeConfig::default();
    let (sink, handles) = CaptureSink::new(barcode);

    let cfg = SchedulerConfig {
        renderer: test_renderer_config(320, 264, Some(3)),
        session_id: "test-device-lost-invalid".into(),
    };
    let scheduler = RenderScheduler::spawn(cfg, Box::new(sink)).expect("spawn scheduler");

    // Submit 10 frames sequentially (waiting for each so none are coalesced).
    // gen=3 triggers simulated device.destroy(); 1/10 = 10% > 1% -> valid == false.
    for frame_gen in 1..=10_u32 {
        scheduler.submit(FrameRequest::new(frame_gen, u64::from(frame_gen), true));
        scheduler
            .wait_idle(Duration::from_secs(10))
            .expect("wait idle");
    }

    let stats = scheduler.shutdown().expect("clean shutdown");
    assert_eq!(stats.device_lost_events, 1, "expected 1 device-lost event");
    assert_eq!(
        stats.frames_dropped_error, 1,
        "expected 1 frame dropped due to device-lost"
    );
    assert!(
        !stats.valid,
        "1/10 = 10% error drop must mark run invalid (> 1% rule)"
    );
    assert_eq!(
        stats.frames_presented, 9,
        "remaining 9 frames should render and present after recovery"
    );

    let gens = handles.presented_gens.lock().expect("lock gens");
    assert!(!gens.contains(&3), "gen=3 should have been dropped");
    assert!(gens.contains(&4), "gen=4 should succeed after recovery");
    assert_eq!(gens.last().copied(), Some(10));
}

// TC-INT-SPKPRV-005
#[test]
fn tc_int_spkprv_005_device_lost_within_1pct_remains_valid() {
    let _gpu = lock_gpu();
    let barcode = BarcodeConfig::default();
    let (sink, handles) = CaptureSink::new(barcode);

    // 1 error in 105 frames = 0.95% <= 1% -> valid == true.
    let cfg = SchedulerConfig {
        renderer: test_renderer_config(256, 64, Some(5)),
        session_id: "test-device-lost-valid".into(),
    };
    let scheduler = RenderScheduler::spawn(cfg, Box::new(sink)).expect("spawn scheduler");

    for frame_gen in 1..=105_u32 {
        scheduler.submit(FrameRequest::new(frame_gen, u64::from(frame_gen), true));
        scheduler
            .wait_idle(Duration::from_secs(10))
            .expect("wait idle");
    }

    let stats = scheduler.shutdown().expect("clean shutdown");
    assert_eq!(stats.device_lost_events, 1);
    assert_eq!(stats.frames_dropped_error, 1);
    assert!(
        stats.valid,
        "1/105 = 0.95% error drop must remain valid (<= 1% rule)"
    );
    assert_eq!(stats.frames_presented, 104);
    assert_eq!(
        handles.presented_gens.lock().expect("lock").last().copied(),
        Some(105)
    );
}

#[test]
fn gpu_pattern_is_bit_exact_with_cpu_reference() {
    let _gpu = lock_gpu();
    let barcode = BarcodeConfig::default();
    let (sink, handles) = CaptureSink::new(barcode);
    let width = 320_u32;
    let height = 264_u32;

    let cfg = SchedulerConfig {
        renderer: test_renderer_config(width, height, None),
        session_id: "test-bit-exact".into(),
    };
    let scheduler = RenderScheduler::spawn(cfg, Box::new(sink)).expect("spawn scheduler");

    for frame_gen in 1..=6_u32 {
        scheduler.submit(FrameRequest::new(frame_gen, u64::from(frame_gen), true));
        scheduler
            .wait_idle(Duration::from_secs(10))
            .expect("wait idle");
    }

    let stats = scheduler.shutdown().expect("shutdown");
    assert!(stats.valid);
    assert_eq!(stats.frames_presented, 6);

    let decoded = handles.decoded_barcodes.lock().expect("lock decoded");
    assert_eq!(decoded.len(), 6);
    for (idx, &(top, bottom)) in decoded.iter().enumerate() {
        let expected = u32::try_from(idx + 1).expect("u32");
        assert_eq!(top, expected, "top barcode mismatch");
        assert_eq!(bottom, expected, "bottom barcode mismatch (tearing?)");
    }

    let last = handles
        .last_tight_pixels
        .lock()
        .expect("lock last")
        .clone()
        .expect("last frame captured");
    assert_eq!(last.0, 6);
    let cpu_ref = render_reference_pattern_cpu(width, height, 6, barcode);
    assert_eq!(
        checksum_region_fnv1a(&last.3, width * 4, 256, 256),
        checksum_region_fnv1a(&cpu_ref, width * 4, 256, 256),
        "256x256 checksum must match CPU reference"
    );
    assert_eq!(
        last.3, cpu_ref,
        "full GPU frame must be bit-exact with CPU reference"
    );
}

#[test]
fn scheduler_coalesces_burst_inputs_to_latest_gen_and_exports_span_json() {
    let _gpu = lock_gpu();
    let recorder = SpanRecorder::new();

    let barcode = BarcodeConfig::default();
    let (sink, handles) = CaptureSink::new(barcode);

    // Give a small GPU load so a rapid burst of 40 inputs is guaranteed to coalesce.
    let mut renderer = test_renderer_config(512, 512, None);
    renderer.gpu_load_ms = 2.0;
    renderer.gpu_load_pixels = 256 * 256;

    let cfg = SchedulerConfig {
        renderer,
        session_id: "test-coalesce-spans".into(),
    };

    let scheduler =
        RenderScheduler::spawn_with_recorder(cfg, Box::new(sink), Some(recorder.clone()))
            .expect("spawn scheduler");

    for frame_gen in 1..=40_u32 {
        scheduler.submit(FrameRequest::new(
            frame_gen,
            u64::from(frame_gen),
            frame_gen == 40,
        ));
    }
    scheduler
        .wait_idle(Duration::from_secs(30))
        .expect("wait idle");

    let stats = scheduler.shutdown().expect("shutdown");
    assert_eq!(stats.inputs, 40);
    assert!(
        stats.frames_coalesced > 0,
        "burst of 40 inputs should coalesce intermediate gens (rendered={}, coalesced={})",
        stats.frames_presented,
        stats.frames_coalesced
    );

    let gens = handles.presented_gens.lock().expect("lock gens");
    assert_eq!(
        gens.last().copied(),
        Some(40),
        "latest gen must always be presented"
    );
    for pair in gens.windows(2) {
        assert!(
            pair[1] > pair[0],
            "presented gens must strictly increase (no time-travel)"
        );
    }

    // Export tracing spans to JSON and verify render + readback spans exist.
    let json_str = recorder.to_json_pretty().expect("serialize span JSON");
    let parsed: serde_json::Value = serde_json::from_str(&json_str).expect("valid JSON");
    let spans = parsed["spans"].as_array().expect("spans array");
    assert!(
        spans.iter().any(|s| s["name"] == "render"),
        "JSON must contain render spans: {json_str}"
    );
    assert!(
        spans.iter().any(|s| s["name"] == "readback"),
        "JSON must contain readback spans: {json_str}"
    );
    assert!(
        parsed["summary"]["render_ms"]["n"].as_u64().unwrap_or(0) >= 1,
        "summary.render_ms must have n >= 1"
    );
    assert!(
        parsed["summary"]["readback_ms"]["n"].as_u64().unwrap_or(0) >= 1,
        "summary.readback_ms must have n >= 1"
    );
}
