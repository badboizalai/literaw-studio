// TC-UNIT-SPKPRV-003: Schema validator tests against contracts/bench-result.schema.json.
import { describe, expect, it } from "vitest";
import { validateBenchResult, type BenchResult } from "../src/lib/schemaValidator";

function makeValidResult(): BenchResult {
  return {
    run_id: "c3-s1-r1-20261219-001",
    spec: "SPEC-F02",
    mode: "C3",
    scenario: "S1",
    resolution: { w: 1920, h: 1080, dpr: 1 },
    gpu_load_ms: 8.0,
    machine: "M-B",
    env: {
      os: "windows",
      os_build: "10.0.26100",
      cpu: "AMD Ryzen",
      ram_gb: 32,
      gpu: "NVIDIA GeForce RTX 5070 Ti",
      gpu_driver: "572.00",
      wgpu_backend: "dx12",
      webview: "134.0.3124.72",
      tauri: "2.0.0",
      refresh_hz: 60,
      power: "High performance",
    },
    valid: true,
    fallback_reason: null,
    inputs: 600,
    frames_presented: 580,
    frames_coalesced: 20,
    frames_dropped_error: 0,
    e2e_ms: { n: 600, p50: 14.2, p95: 22.8, p99: 28.1, max: 31.0 },
    display_fps: { median: 58, p5: 52 },
    stages: {
      render_ms: { n: 580, p50: 8.1, p95: 9.2, p99: 10.1, max: 11.4 },
      readback_ms: { n: 580, p50: 0.4, p95: 0.6, p99: 0.8, max: 1.2 },
      encode_or_copy_ms: { n: 580, p50: 0.3, p95: 0.5, p99: 0.7, max: 1.0 },
      send_ms: { n: 580, p50: 0.5, p95: 0.9, p99: 1.1, max: 1.5 },
      receive_to_upload_ms: { n: 580, p50: 0.2, p95: 0.4, p99: 0.6, max: 0.9 },
      decode_ms: { n: 580, p50: 0.0, p95: 0.0, p99: 0.0, max: 0.0 },
      upload_ms: { n: 580, p50: 1.1, p95: 1.8, p99: 2.3, max: 3.1 },
      draw_ms: { n: 580, p50: 0.2, p95: 0.4, p99: 0.6, max: 0.8 },
    },
    bytes_per_frame: 1920 * 1080 * 4 + 32,
    cpu_pct: { app: 12.5, webview: 9.2, total: 21.7 },
    mem: {
      baseline_mb: 180.0,
      peak_mb: 235.0,
      delta_vs_baseline_mb: 55.0,
      growth_pct: 1.2,
    },
    validation: {
      frames: 300,
      bad_frames: 0,
      torn: 0,
      time_travel: 0,
      pixel_exact_checked: true,
    },
  };
}

describe("TC-UNIT-SPKPRV-003: bench-result.schema.json validator", () => {
  it("accepts a valid C3 S1/R1 benchmark result", () => {
    const res = validateBenchResult(makeValidResult());
    expect(res.valid).toBe(true);
    expect(res.errors).toEqual([]);
  });

  it("rejects missing required fields and wrong spec constant", () => {
    const missing = makeValidResult() as unknown as Record<string, unknown>;
    delete missing.e2e_ms;
    const r1 = validateBenchResult(missing);
    expect(r1.valid).toBe(false);
    expect(r1.errors.some((e) => e.includes("e2e_ms"))).toBe(true);

    const wrongSpec = { ...makeValidResult(), spec: "SPEC-F01" };
    const r2 = validateBenchResult(wrongSpec);
    expect(r2.valid).toBe(false);
    expect(r2.errors.some((e) => e.includes("spec"))).toBe(true);
  });

  it("rejects invalid enums, machine pattern, additionalProperties, and bad dist", () => {
    const badMode = { ...makeValidResult(), mode: "D1" };
    expect(validateBenchResult(badMode).valid).toBe(false);

    const badMachine = { ...makeValidResult(), machine: "M-1" };
    expect(validateBenchResult(badMachine).valid).toBe(false);

    const extraProp = { ...makeValidResult(), unexpected_field: 123 };
    const rExtra = validateBenchResult(extraProp);
    expect(rExtra.valid).toBe(false);
    expect(rExtra.errors.some((e) => e.includes("unexpected_field"))).toBe(true);

    const badDist = {
      ...makeValidResult(),
      e2e_ms: { n: 10.5, p50: 1, p95: 2, p99: Number.NaN },
    };
    expect(validateBenchResult(badDist).valid).toBe(false);

    const badEnv = {
      ...makeValidResult(),
      env: { ...makeValidResult().env, os: "macos" },
    };
    expect(validateBenchResult(badEnv).valid).toBe(false);
  });
});
