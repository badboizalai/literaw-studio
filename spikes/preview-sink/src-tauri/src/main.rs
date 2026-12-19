//! Headless CLI runner for the SPEC-F02 Rust preview-sink harness.
//!
//! Runs calibrated GPU render + 3-slot `map_async` readback through the coalescing scheduler
//! on Windows DX12 or WSL Vulkan (lavapipe/dzn), and prints JSON containing adapter metadata,
//! scheduler statistics, and captured `render`/`readback` tracing spans.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use serde::Serialize;
use spike_preview_sink::barcode::BarcodeConfig;
use spike_preview_sink::renderer::{RendererConfig, WgpuBackendChoice};
use spike_preview_sink::scenarios::BenchScenarios;
use spike_preview_sink::scheduler::{
    FrameRequest, RenderScheduler, SchedulerConfig, SchedulerStats,
};
use spike_preview_sink::sink::{NullSink, NullSinkSummary};
use spike_preview_sink::telemetry::{SpanExport, SpanRecorder};

#[derive(Debug)]
struct CliArgs {
    resolution: String,
    frames: u32,
    rate_hz: u32,
    gpu_load_ms: f64,
    gpu_load_mp: u32,
    backend: WgpuBackendChoice,
    adapter_filter: Option<String>,
    device_lost_at: Option<u32>,
    verify_barcode: bool,
    include_spans: bool,
    scenarios_path: Option<PathBuf>,
    out_path: Option<PathBuf>,
}

impl Default for CliArgs {
    fn default() -> Self {
        Self {
            resolution: "R2".to_owned(),
            frames: 60,
            rate_hz: 60,
            gpu_load_ms: 8.0,
            gpu_load_mp: 4,
            backend: WgpuBackendChoice::from_env(),
            adapter_filter: RendererConfig::adapter_filter_from_env(),
            device_lost_at: RendererConfig::device_lost_at_from_env(),
            verify_barcode: true,
            include_spans: true,
            scenarios_path: None,
            out_path: None,
        }
    }
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = CliArgs::default();
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut next_val = || it.next().ok_or_else(|| format!("missing value for {flag}"));
        match flag.as_str() {
            "--res" | "--resolution" => args.resolution = next_val()?,
            "--frames" => {
                args.frames = next_val()?
                    .parse::<u32>()
                    .map_err(|e| format!("invalid --frames: {e}"))?;
            }
            "--rate-hz" => {
                args.rate_hz = next_val()?
                    .parse::<u32>()
                    .map_err(|e| format!("invalid --rate-hz: {e}"))?;
            }
            "--gpu-load-ms" => {
                args.gpu_load_ms = next_val()?
                    .parse::<f64>()
                    .map_err(|e| format!("invalid --gpu-load-ms: {e}"))?;
            }
            "--gpu-load-mp" => {
                args.gpu_load_mp = next_val()?
                    .parse::<u32>()
                    .map_err(|e| format!("invalid --gpu-load-mp: {e}"))?;
            }
            "--backend" => args.backend = WgpuBackendChoice::parse(&next_val()?),
            "--adapter" => args.adapter_filter = Some(next_val()?),
            "--device-lost-at" => {
                args.device_lost_at = Some(
                    next_val()?
                        .parse::<u32>()
                        .map_err(|e| format!("invalid --device-lost-at: {e}"))?,
                );
            }
            "--no-verify" => args.verify_barcode = false,
            "--no-raw-spans" => args.include_spans = false,
            "--scenarios" => args.scenarios_path = Some(PathBuf::from(next_val()?)),
            "--out" => args.out_path = Some(PathBuf::from(next_val()?)),
            "--help" | "-h" => {
                return Err(
                    "Usage: spike-preview-sink [--res R1|R2|R3|WxH] [--frames N] [--rate-hz 60|0] \
                     [--gpu-load-ms F] [--gpu-load-mp N] [--backend auto|dx12|vulkan|gl] \
                     [--adapter FILTER] [--device-lost-at GEN] [--no-verify] [--no-raw-spans] \
                     [--scenarios PATH] [--out PATH]"
                        .to_owned(),
                );
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(args)
}

fn resolve_dimensions(
    spec: &str,
    scenarios: Option<&BenchScenarios>,
) -> Result<(u32, u32), String> {
    if let Some(sc) = scenarios
        && let Some(res) = sc.resolutions.get(spec)
    {
        return Ok((res.w, res.h));
    }
    if let Some((w_str, h_str)) = spec.split_once('x').or_else(|| spec.split_once('X')) {
        let w = w_str
            .parse::<u32>()
            .map_err(|e| format!("invalid width in {spec}: {e}"))?;
        let h = h_str
            .parse::<u32>()
            .map_err(|e| format!("invalid height in {spec}: {e}"))?;
        return Ok((w, h));
    }
    match spec {
        "R1" => Ok((1920, 1080)),
        "R2" => Ok((2560, 1440)),
        "R3" => Ok((3840, 2160)),
        other => Err(format!("unknown resolution '{other}'")),
    }
}

#[derive(Serialize)]
struct HarnessRunReport {
    resolution: ResolutionOut,
    elapsed_ms: f64,
    effective_fps: f64,
    stats: SchedulerStats,
    validation: NullSinkSummary,
    tracing: SpanExport,
}

#[derive(Serialize)]
struct ResolutionOut {
    w: u32,
    h: u32,
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let scenarios = args
        .scenarios_path
        .as_deref()
        .map(BenchScenarios::from_file)
        .transpose()
        .map_err(|e| e.to_string())?;
    let (width, height) = resolve_dimensions(&args.resolution, scenarios.as_ref())?;
    let barcode = scenarios
        .as_ref()
        .map_or_else(BarcodeConfig::default, |s| s.validation.barcode);

    let recorder = SpanRecorder::new();
    let (sink, sink_counters) = NullSink::new(barcode, args.verify_barcode);
    let sched_cfg = SchedulerConfig {
        renderer: RendererConfig {
            width,
            height,
            backend: args.backend,
            adapter_filter: args.adapter_filter,
            gpu_load_ms: args.gpu_load_ms,
            gpu_load_pixels: args.gpu_load_mp.saturating_mul(1_000_000).max(256),
            barcode,
            device_lost_at: args.device_lost_at,
        },
        session_id: "cli-headless".into(),
    };

    let scheduler =
        RenderScheduler::spawn_with_recorder(sched_cfg, Box::new(sink), Some(recorder.clone()))
            .map_err(|e| e.to_string())?;

    let t0 = Instant::now();
    let interval = if args.rate_hz > 0 {
        Some(Duration::from_secs_f64(1.0 / f64::from(args.rate_hz)))
    } else {
        None
    };

    for idx in 1..=args.frames {
        scheduler.submit(FrameRequest::new(idx, u64::from(idx), idx == args.frames));
        if let Some(step) = interval {
            let target = t0 + step.saturating_mul(idx);
            let now = Instant::now();
            if target > now {
                std::thread::sleep(target - now);
            }
        } else {
            scheduler
                .wait_idle(Duration::from_secs(30))
                .map_err(|e| e.to_string())?;
        }
    }

    scheduler
        .wait_idle(Duration::from_mins(1))
        .map_err(|e| e.to_string())?;
    let elapsed_s = t0.elapsed().as_secs_f64();
    let stats = scheduler.shutdown().map_err(|e| e.to_string())?;

    let mut tracing = recorder.export();
    if !args.include_spans {
        tracing.spans.clear();
    }

    #[allow(clippy::cast_precision_loss)]
    let effective_fps = if elapsed_s > 0.0 {
        (stats.frames_presented as f64) / elapsed_s
    } else {
        0.0
    };

    let report = HarnessRunReport {
        resolution: ResolutionOut {
            w: width,
            h: height,
        },
        elapsed_ms: elapsed_s * 1000.0,
        effective_fps,
        stats,
        validation: sink_counters.snapshot(),
        tracing,
    };

    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    if let Some(out) = args.out_path {
        std::fs::write(&out, &json)
            .map_err(|e| format!("failed to write {}: {e}", out.display()))?;
    } else {
        println!("{json}");
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}
