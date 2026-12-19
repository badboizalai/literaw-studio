/**
 * Zero-dependency validator for `contracts/bench-result.schema.json` (SPEC-F02 REQ-F02-11).
 */

import type { StageDist } from "./stats";

export type BenchMode = "B" | "B-repost" | "C1" | "C2" | "C3" | "A";
export type BenchScenario = "S1" | "S2" | "S3" | "S4" | "S5" | "S6";
export type BenchOs = "windows" | "linux-wslg";
export type WgpuBackend = "dx12" | "vulkan" | "gl";

export interface BenchResult {
  run_id: string;
  spec: "SPEC-F02";
  mode: BenchMode;
  scenario: BenchScenario;
  resolution: { w: number; h: number; dpr: number };
  gpu_load_ms?: number;
  machine: string;
  env: {
    os: BenchOs;
    os_build: string;
    cpu?: string;
    ram_gb?: number;
    gpu: string;
    gpu_driver: string;
    wgpu_backend?: WgpuBackend;
    webview?: string;
    tauri?: string;
    refresh_hz: number;
    power?: string;
  };
  valid: boolean;
  fallback_reason?: string | null;
  inputs?: number;
  frames_presented?: number;
  frames_coalesced?: number;
  frames_dropped_error?: number;
  e2e_ms: StageDist;
  display_fps: { median?: number; p5?: number };
  stages: {
    render_ms?: StageDist;
    readback_ms?: StageDist;
    encode_or_copy_ms?: StageDist;
    send_ms?: StageDist;
    receive_to_upload_ms?: StageDist;
    decode_ms?: StageDist;
    upload_ms?: StageDist;
    draw_ms?: StageDist;
  };
  bytes_per_frame?: number;
  cpu_pct?: { app?: number; webview?: number; total?: number };
  mem: {
    baseline_mb?: number;
    peak_mb?: number;
    delta_vs_baseline_mb?: number;
    growth_pct?: number;
  };
  validation?: {
    frames?: number;
    bad_frames?: number;
    torn?: number;
    time_travel?: number;
    pixel_exact_checked?: boolean;
  };
  mode_a_probe?: {
    surface_visible?: boolean;
    dom_overlay_visible?: boolean;
    resize_dpi_ok?: boolean;
    notes?: string;
  };
}

export interface ValidationReport {
  valid: boolean;
  errors: string[];
}

const ALLOWED_TOP_KEYS = new Set([
  "run_id",
  "spec",
  "mode",
  "scenario",
  "resolution",
  "gpu_load_ms",
  "machine",
  "env",
  "valid",
  "fallback_reason",
  "inputs",
  "frames_presented",
  "frames_coalesced",
  "frames_dropped_error",
  "e2e_ms",
  "display_fps",
  "stages",
  "bytes_per_frame",
  "cpu_pct",
  "mem",
  "validation",
  "mode_a_probe",
]);

const REQUIRED_TOP_KEYS = [
  "run_id",
  "spec",
  "mode",
  "scenario",
  "resolution",
  "machine",
  "env",
  "valid",
  "e2e_ms",
  "display_fps",
  "stages",
  "mem",
] as const;

const MODES = new Set(["B", "B-repost", "C1", "C2", "C3", "A"]);
const SCENARIOS = new Set(["S1", "S2", "S3", "S4", "S5", "S6"]);
const OS_VALUES = new Set(["windows", "linux-wslg"]);
const WGPU_BACKENDS = new Set(["dx12", "vulkan", "gl"]);
const MACHINE_PATTERN = /^M-[A-Z]$/;

function isObject(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

function isFiniteNumber(v: unknown): v is number {
  return typeof v === "number" && Number.isFinite(v);
}

function isInteger(v: unknown): v is number {
  return typeof v === "number" && Number.isInteger(v);
}

function validateDist(v: unknown, path: string, errors: string[]): void {
  if (!isObject(v)) {
    errors.push(`${path}: expected object`);
    return;
  }
  if (!isInteger(v.n)) errors.push(`${path}.n: expected integer`);
  if (!isFiniteNumber(v.p50)) errors.push(`${path}.p50: expected finite number`);
  if (!isFiniteNumber(v.p95)) errors.push(`${path}.p95: expected finite number`);
  if (!isFiniteNumber(v.p99)) errors.push(`${path}.p99: expected finite number`);
  if (v.max !== undefined && !isFiniteNumber(v.max)) {
    errors.push(`${path}.max: expected finite number`);
  }
}

export function validateBenchResult(data: unknown): ValidationReport {
  const errors: string[] = [];
  if (!isObject(data)) {
    return { valid: false, errors: ["root: expected object"] };
  }

  for (const key of Object.keys(data)) {
    if (!ALLOWED_TOP_KEYS.has(key)) {
      errors.push(`root.${key}: additional property not allowed`);
    }
  }

  for (const req of REQUIRED_TOP_KEYS) {
    if (!(req in data) || data[req] === undefined) {
      errors.push(`root.${req}: missing required property`);
    }
  }

  if (typeof data.run_id !== "string") errors.push("run_id: expected string");
  if (data.spec !== "SPEC-F02") errors.push('spec: must equal "SPEC-F02"');
  if (typeof data.mode !== "string" || !MODES.has(data.mode)) {
    errors.push("mode: must be one of B, B-repost, C1, C2, C3, A");
  }
  if (typeof data.scenario !== "string" || !SCENARIOS.has(data.scenario)) {
    errors.push("scenario: must be one of S1..S6");
  }
  if (typeof data.machine !== "string" || !MACHINE_PATTERN.test(data.machine)) {
    errors.push("machine: must match ^M-[A-Z]$");
  }
  if (typeof data.valid !== "boolean") errors.push("valid: expected boolean");

  if (data.gpu_load_ms !== undefined && !isFiniteNumber(data.gpu_load_ms)) {
    errors.push("gpu_load_ms: expected number");
  }
  if (
    data.fallback_reason !== undefined &&
    data.fallback_reason !== null &&
    typeof data.fallback_reason !== "string"
  ) {
    errors.push("fallback_reason: expected string or null");
  }
  for (const intKey of [
    "inputs",
    "frames_presented",
    "frames_coalesced",
    "frames_dropped_error",
  ] as const) {
    if (data[intKey] !== undefined && !isInteger(data[intKey])) {
      errors.push(`${intKey}: expected integer`);
    }
  }
  if (data.bytes_per_frame !== undefined && !isFiniteNumber(data.bytes_per_frame)) {
    errors.push("bytes_per_frame: expected number");
  }

  // resolution
  if (isObject(data.resolution)) {
    if (!isInteger(data.resolution.w)) errors.push("resolution.w: expected integer");
    if (!isInteger(data.resolution.h)) errors.push("resolution.h: expected integer");
    if (!isFiniteNumber(data.resolution.dpr)) errors.push("resolution.dpr: expected number");
  } else {
    errors.push("resolution: expected object");
  }

  // env
  if (isObject(data.env)) {
    if (typeof data.env.os !== "string" || !OS_VALUES.has(data.env.os)) {
      errors.push("env.os: must be windows or linux-wslg");
    }
    if (typeof data.env.os_build !== "string") errors.push("env.os_build: expected string");
    if (typeof data.env.gpu !== "string") errors.push("env.gpu: expected string");
    if (typeof data.env.gpu_driver !== "string") errors.push("env.gpu_driver: expected string");
    if (!isFiniteNumber(data.env.refresh_hz)) errors.push("env.refresh_hz: expected number");
    if (
      data.env.wgpu_backend !== undefined &&
      (typeof data.env.wgpu_backend !== "string" || !WGPU_BACKENDS.has(data.env.wgpu_backend))
    ) {
      errors.push("env.wgpu_backend: must be dx12, vulkan, or gl");
    }
    for (const optStr of ["cpu", "webview", "tauri", "power"] as const) {
      if (data.env[optStr] !== undefined && typeof data.env[optStr] !== "string") {
        errors.push(`env.${optStr}: expected string`);
      }
    }
    if (data.env.ram_gb !== undefined && !isFiniteNumber(data.env.ram_gb)) {
      errors.push("env.ram_gb: expected number");
    }
  } else {
    errors.push("env: expected object");
  }

  // e2e_ms
  if ("e2e_ms" in data) {
    validateDist(data.e2e_ms, "e2e_ms", errors);
  }

  // display_fps
  if (isObject(data.display_fps)) {
    if (data.display_fps.median !== undefined && !isFiniteNumber(data.display_fps.median)) {
      errors.push("display_fps.median: expected number");
    }
    if (data.display_fps.p5 !== undefined && !isFiniteNumber(data.display_fps.p5)) {
      errors.push("display_fps.p5: expected number");
    }
  } else {
    errors.push("display_fps: expected object");
  }

  // stages
  if (isObject(data.stages)) {
    for (const stageKey of [
      "render_ms",
      "readback_ms",
      "encode_or_copy_ms",
      "send_ms",
      "receive_to_upload_ms",
      "decode_ms",
      "upload_ms",
      "draw_ms",
    ] as const) {
      if (data.stages[stageKey] !== undefined) {
        validateDist(data.stages[stageKey], `stages.${stageKey}`, errors);
      }
    }
  } else {
    errors.push("stages: expected object");
  }

  // cpu_pct
  if (data.cpu_pct !== undefined) {
    if (!isObject(data.cpu_pct)) {
      errors.push("cpu_pct: expected object");
    } else {
      for (const k of ["app", "webview", "total"] as const) {
        if (data.cpu_pct[k] !== undefined && !isFiniteNumber(data.cpu_pct[k])) {
          errors.push(`cpu_pct.${k}: expected number`);
        }
      }
    }
  }

  // mem
  if (isObject(data.mem)) {
    for (const k of ["baseline_mb", "peak_mb", "delta_vs_baseline_mb", "growth_pct"] as const) {
      if (data.mem[k] !== undefined && !isFiniteNumber(data.mem[k])) {
        errors.push(`mem.${k}: expected number`);
      }
    }
  } else {
    errors.push("mem: expected object");
  }

  // validation
  if (data.validation !== undefined) {
    if (!isObject(data.validation)) {
      errors.push("validation: expected object");
    } else {
      for (const k of ["frames", "bad_frames", "torn", "time_travel"] as const) {
        if (data.validation[k] !== undefined && !isInteger(data.validation[k])) {
          errors.push(`validation.${k}: expected integer`);
        }
      }
      if (
        data.validation.pixel_exact_checked !== undefined &&
        typeof data.validation.pixel_exact_checked !== "boolean"
      ) {
        errors.push("validation.pixel_exact_checked: expected boolean");
      }
    }
  }

  // mode_a_probe
  if (data.mode_a_probe !== undefined) {
    if (!isObject(data.mode_a_probe)) {
      errors.push("mode_a_probe: expected object");
    } else {
      for (const k of ["surface_visible", "dom_overlay_visible", "resize_dpi_ok"] as const) {
        if (data.mode_a_probe[k] !== undefined && typeof data.mode_a_probe[k] !== "boolean") {
          errors.push(`mode_a_probe.${k}: expected boolean`);
        }
      }
      if (data.mode_a_probe.notes !== undefined && typeof data.mode_a_probe.notes !== "string") {
        errors.push("mode_a_probe.notes: expected string");
      }
    }
  }

  return { valid: errors.length === 0, errors };
}
