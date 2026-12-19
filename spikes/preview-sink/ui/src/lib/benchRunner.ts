/**
 * End-to-end benchmark & validation runner (`REQ-F02-03`, `REQ-F02-04`, `REQ-F02-11`).
 * Coordinates FrameSource, WebGl2PreviewView, 60 Hz InputDriver, 1 Hz ProcessMetricsSampler,
 * validation readPixels checks, Rust stage telemetry merge, and bench-result.schema.json export.
 */

import { invoke } from "@tauri-apps/api/core";
import { validateFramePixels } from "./barcode";
import type { FrameSource } from "./frameSource/types";
import type { WebGl2PreviewView } from "./glView";
import { ProcessMetricsSampler, runInputDriver, waitNextRaf } from "./inputDriver";
import {
  validateBenchResult,
  type BenchMode,
  type BenchResult,
  type BenchScenario,
  type ValidationReport,
} from "./schemaValidator";
import {
  computeDisplayFps,
  computeDist,
  computeMemSummary,
  isRunValid,
  matchInputsToFrames,
  type PresentedFrame,
  type StageDist,
} from "./stats";

export interface BenchRunConfig {
  mode: BenchMode;
  scenario: BenchScenario;
  width: number;
  height: number;
  machine: string;
  gpuLoadMs: number;
  inputs: number;
  rateHz: number;
  validationMode: boolean;
  pixelExactCheck: boolean;
  sessionId: string;
  /** Optional custom input dispatcher (used for testing or standalone synthetic mode). */
  dispatchInput?: (gen: number, isFinal: boolean) => Promise<void> | void;
}

export interface RustEnvInfo {
  os: "windows" | "linux-wslg";
  os_build: string;
  cpu?: string;
  ram_gb?: number;
  gpu: string;
  gpu_driver: string;
  wgpu_backend?: "dx12" | "vulkan" | "gl";
  webview?: string;
  tauri?: string;
  refresh_hz: number;
  power?: string;
}

export interface RustRunSummary {
  frames_dropped_error: number;
  fallback_reason?: string | null;
  stages: {
    render_ms?: StageDist;
    readback_ms?: StageDist;
    encode_or_copy_ms?: StageDist;
    send_ms?: StageDist;
  };
}

export interface BenchRunOutput {
  result: BenchResult;
  schemaValidation: ValidationReport;
  json: string;
}

function defaultEnvFallback(): RustEnvInfo {
  return {
    os: "windows",
    os_build: "unknown",
    gpu: "unknown",
    gpu_driver: "unknown",
    wgpu_backend: "dx12",
    webview: navigator.userAgent,
    tauri: "2.x",
    refresh_hz: 60,
  };
}

async function fetchEnvInfo(): Promise<RustEnvInfo> {
  try {
    return await invoke<RustEnvInfo>("spike_get_env");
  } catch {
    return defaultEnvFallback();
  }
}

export async function runBenchmark(
  cfg: BenchRunConfig,
  source: FrameSource,
  view: WebGl2PreviewView,
  onStatus?: (msg: string) => void,
  signal?: AbortSignal,
): Promise<BenchRunOutput> {
  const dpr = typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1;
  view.resize(cfg.width, cfg.height);

  const presented: PresentedFrame[] = [];
  const receiveToUploadMs: number[] = [];
  const decodeMsSamples: number[] = [];
  const uploadMsSamples: number[] = [];
  const drawMsSamples: number[] = [];
  let bytesSum = 0;
  let bytesCount = 0;

  let valFrames = 0;
  let valBadFrames = 0;
  let valTorn = 0;
  let valTimeTravel = 0;
  let lastValidatedGen = 0;
  let pendingRaf = false;
  let latestDrawnGen = 0;

  await source.start((meta, px) => {
    const tUploadStart = performance.now();
    if (meta.tReceive !== undefined) {
      receiveToUploadMs.push(Math.max(0, tUploadStart - meta.tReceive));
    }
    if (meta.decodeMs !== undefined) {
      decodeMsSamples.push(meta.decodeMs);
    }
    if (meta.bytesReceived !== undefined) {
      bytesSum += meta.bytesReceived;
      bytesCount += 1;
    }

    const timings = view.uploadAndDraw(px, meta.w, meta.h, meta.stride, meta.dirty);
    uploadMsSamples.push(timings.uploadMs);
    drawMsSamples.push(timings.drawMs);
    latestDrawnGen = meta.gen;

    if (cfg.validationMode) {
      const readback = view.readPixelsTopDown();
      const check = validateFramePixels(
        readback,
        cfg.width,
        cfg.height,
        cfg.width * 4,
        meta.gen,
        lastValidatedGen,
        cfg.pixelExactCheck,
      );
      valFrames += 1;
      if (check.badFrame) valBadFrames += 1;
      if (check.torn) valTorn += 1;
      if (check.timeTravel) valTimeTravel += 1;
      if (check.topGen !== null && check.topGen > lastValidatedGen) {
        lastValidatedGen = check.topGen;
      }
    }

    if (!pendingRaf) {
      pendingRaf = true;
      const frameGen = latestDrawnGen;
      void waitNextRaf().then((tPresent) => {
        pendingRaf = false;
        presented.push({ gen: frameGen, tPresent });
      });
    }
  });

  const sampler = new ProcessMetricsSampler();
  sampler.start(1000);

  onStatus?.(`Running ${cfg.mode} ${cfg.scenario} (${cfg.width}x${cfg.height})...`);

  const inputs = await runInputDriver(
    {
      rateHz: cfg.rateHz,
      totalInputs: cfg.inputs,
      dispatch: async (gen, isFinal) => {
        if (cfg.dispatchInput) {
          await cfg.dispatchInput(gen, isFinal);
          return;
        }
        try {
          await invoke("dev_set_params", {
            sessionId: cfg.sessionId,
            gen,
            paramsVersion: gen,
            isFinal,
          });
        } catch {
          // Allow standalone browser testing when Tauri backend is not attached.
        }
      },
      onProgress: (sent, total) => {
        if (sent % 30 === 0 || sent === total) {
          onStatus?.(`Input ${sent}/${total} (presented=${presented.length})`);
        }
      },
    },
    signal,
  );

  // Allow trailing frames to land on the next rAF.
  await waitNextRaf();
  await waitNextRaf();

  source.stop();
  const memSamples = sampler.stop();
  const env = await fetchEnvInfo();

  let rustSummary: RustRunSummary = {
    frames_dropped_error: 0,
    fallback_reason: null,
    stages: {},
  };
  try {
    rustSummary = await invoke<RustRunSummary>("spike_finish_run", {
      sessionId: cfg.sessionId,
    });
  } catch {
    // Fallback when running without Rust Tauri commands.
  }

  const matched = matchInputsToFrames(inputs, presented);
  const e2eDist = computeDist(matched.e2eSamplesMs) ?? { n: 0, p50: 0, p95: 0, p99: 0, max: 0 };
  const fps = computeDisplayFps(presented);
  const mem = computeMemSummary(memSamples);
  const valid = isRunValid(presented.length, rustSummary.frames_dropped_error);

  const cpuSamples = memSamples.filter((s) => s.cpuTotalPct !== undefined);
  const cpuAvg =
    cpuSamples.length > 0
      ? {
          app: Number(
            (cpuSamples.reduce((a, b) => a + (b.cpuAppPct ?? 0), 0) / cpuSamples.length).toFixed(2),
          ),
          webview: Number(
            (
              cpuSamples.reduce((a, b) => a + (b.cpuWebviewPct ?? 0), 0) / cpuSamples.length
            ).toFixed(2),
          ),
          total: Number(
            (cpuSamples.reduce((a, b) => a + (b.cpuTotalPct ?? 0), 0) / cpuSamples.length).toFixed(
              2,
            ),
          ),
        }
      : undefined;

  const stages: BenchResult["stages"] = {
    ...rustSummary.stages,
  };
  const r2u = computeDist(receiveToUploadMs);
  if (r2u) stages.receive_to_upload_ms = r2u;
  const dec = computeDist(decodeMsSamples);
  if (dec) stages.decode_ms = dec;
  const upl = computeDist(uploadMsSamples);
  if (upl) stages.upload_ms = upl;
  const drw = computeDist(drawMsSamples);
  if (drw) stages.draw_ms = drw;

  const result: BenchResult = {
    run_id: `${cfg.mode.toLowerCase()}-${cfg.scenario.toLowerCase()}-${cfg.width}x${cfg.height}-${Date.now()}`,
    spec: "SPEC-F02",
    mode: cfg.mode,
    scenario: cfg.scenario,
    resolution: { w: cfg.width, h: cfg.height, dpr },
    gpu_load_ms: cfg.gpuLoadMs,
    machine: cfg.machine,
    env,
    valid,
    fallback_reason: rustSummary.fallback_reason ?? null,
    inputs: inputs.length,
    frames_presented: presented.length,
    frames_coalesced: matched.coalescedInputs,
    frames_dropped_error: rustSummary.frames_dropped_error,
    e2e_ms: e2eDist,
    display_fps: fps,
    stages,
    bytes_per_frame: bytesCount > 0 ? Math.round(bytesSum / bytesCount) : 0,
    ...(cpuAvg ? { cpu_pct: cpuAvg } : {}),
    mem,
    ...(cfg.validationMode
      ? {
          validation: {
            frames: valFrames,
            bad_frames: valBadFrames,
            torn: valTorn,
            time_travel: valTimeTravel,
            pixel_exact_checked: cfg.pixelExactCheck,
          },
        }
      : {}),
  };

  const schemaValidation = validateBenchResult(result);
  const json = JSON.stringify(result, null, 2);
  return { result, schemaValidation, json };
}
