// IPC round-trip & binary frame throughput benchmark (SPEC-F04 §5, AC-F04-07).
// - TC-PERF-IPC-001: app_ping round-trip (10,000 calls, performance.now()), p95 <= 1 ms, p99 <= 3 ms.
// - TC-PERF-IPC-003: 100 x 4 MB binary frame throughput >= 200 MB/s.
// Outputs JSON for the nightly benchmark dashboard (IMP-FND-009).

import { writeFileSync } from "node:fs";
import { parseHeader } from "../src/lib/ipc/frames.ts";

export interface PingBenchResult {
  tc: "TC-PERF-IPC-001";
  mode: "tauri-webview" | "node-harness";
  iterations: number;
  p50_ms: number;
  p95_ms: number;
  p99_ms: number;
  mean_ms: number;
  budget_p95_ms: number;
  budget_p99_ms: number;
  passed: boolean;
}

export interface ChannelBenchResult {
  tc: "TC-PERF-IPC-003";
  packets: number;
  packet_bytes: number;
  total_mb: number;
  elapsed_ms: number;
  throughput_mb_s: number;
  budget_mb_s: number;
  passed: boolean;
}

export interface IpcBenchReport {
  schema: "literaw.bench.ipc.v1";
  timestamp: string;
  platform: string;
  ping: PingBenchResult;
  channel_4mb: ChannelBenchResult;
}

const DEFAULT_PING_ITERATIONS = 10_000;
const CHANNEL_PACKETS = 100;
const CHANNEL_PACKET_BYTES = 4 * 1024 * 1024;
const HEADER_LEN = 16;

function percentile(sorted: number[], p: number): number {
  if (sorted.length === 0) return 0;
  const idx = Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1);
  return sorted[Math.max(0, idx)];
}

function buildFrameBuffer(seq: number, bodyLen: number): ArrayBuffer {
  const buf = new ArrayBuffer(HEADER_LEN + bodyLen);
  const view = new DataView(buf);
  // Magic "LRAW"
  view.setUint8(0, 0x4c);
  view.setUint8(1, 0x52);
  view.setUint8(2, 0x41);
  view.setUint8(3, 0x57);
  // Version = 1 (u16 LE), kind = 1 (HISTOGRAM), flags = 1 (LAST)
  view.setUint16(4, 1, true);
  view.setUint8(6, 1);
  view.setUint8(7, 1);
  view.setUint32(8, seq, true);
  view.setUint32(12, bodyLen, true);
  return buf;
}

// TC-PERF-IPC-001
export async function benchAppPing(
  iterations = DEFAULT_PING_ITERATIONS,
  invokePing?: () => Promise<string>,
): Promise<PingBenchResult> {
  const hasTauri =
    typeof globalThis !== "undefined" &&
    "__TAURI_INTERNALS__" in (globalThis as Record<string, unknown>);

  let mode: "tauri-webview" | "node-harness" = hasTauri ? "tauri-webview" : "node-harness";
  let callPing = invokePing;

  if (!callPing) {
    if (hasTauri) {
      const { commands } = await import("../src/lib/ipc/bindings.ts");
      callPing = async () => {
        const res = await commands.appPing();
        if (res.status !== "ok") {
          throw new Error(`app_ping failed: ${res.error.code}`);
        }
        return res.data;
      };
    } else {
      mode = "node-harness";
      callPing = async () => "pong";
    }
  }

  // Warmup
  for (let i = 0; i < Math.min(100, iterations); i++) {
    await callPing();
  }

  const samples = new Array<number>(iterations);
  let sum = 0;
  for (let i = 0; i < iterations; i++) {
    const t0 = performance.now();
    await callPing();
    const dt = performance.now() - t0;
    samples[i] = dt;
    sum += dt;
  }

  samples.sort((a, b) => a - b);
  const p50 = percentile(samples, 50);
  const p95 = percentile(samples, 95);
  const p99 = percentile(samples, 99);
  const mean = sum / iterations;

  return {
    tc: "TC-PERF-IPC-001",
    mode,
    iterations,
    p50_ms: Number(p50.toFixed(4)),
    p95_ms: Number(p95.toFixed(4)),
    p99_ms: Number(p99.toFixed(4)),
    mean_ms: Number(mean.toFixed(4)),
    budget_p95_ms: 1.0,
    budget_p99_ms: 3.0,
    // node-harness never calls app_ping, so it cannot pass TC-PERF-IPC-001.
    passed: mode === "tauri-webview" && p95 <= 1.0 && p99 <= 3.0,
  };
}

// TC-PERF-IPC-003
export function benchChannel4Mb(
  packets = CHANNEL_PACKETS,
  packetBytes = CHANNEL_PACKET_BYTES,
): ChannelBenchResult {
  const frame = buildFrameBuffer(0, packetBytes);
  const t0 = performance.now();
  let totalBytes = 0;

  for (let i = 0; i < packets; i++) {
    const copy = frame.slice(0);
    const parsed = parseHeader(copy);
    if (!parsed || parsed.body.byteLength !== packetBytes) {
      throw new Error(`Invalid frame at packet ${i}`);
    }
    totalBytes += parsed.body.byteLength;
  }

  const elapsedMs = performance.now() - t0;
  const totalMb = totalBytes / (1024 * 1024);
  const throughputMbS = elapsedMs > 0 ? totalMb / (elapsedMs / 1000) : 0;

  return {
    tc: "TC-PERF-IPC-003",
    packets,
    packet_bytes: packetBytes,
    total_mb: Number(totalMb.toFixed(2)),
    elapsed_ms: Number(elapsedMs.toFixed(2)),
    throughput_mb_s: Number(throughputMbS.toFixed(2)),
    budget_mb_s: 200,
    passed: throughputMbS >= 200,
  };
}

export async function runIpcBenchmarks(): Promise<IpcBenchReport> {
  const ping = await benchAppPing();
  const channel_4mb = benchChannel4Mb();
  return {
    schema: "literaw.bench.ipc.v1",
    timestamp: new Date().toISOString(),
    platform: typeof process !== "undefined" ? `${process.platform}-${process.arch}` : "browser",
    ping,
    channel_4mb,
  };
}

// CLI entry point
const isMain =
  typeof process !== "undefined" &&
  process.argv[1] &&
  process.argv[1].endsWith("ipc-roundtrip.ts");

if (isMain) {
  const outIdx = process.argv.indexOf("--out");
  const outPath = outIdx >= 0 ? process.argv[outIdx + 1] : undefined;

  const report = await runIpcBenchmarks();
  const json = JSON.stringify(report, null, 2);
  if (outPath) {
    writeFileSync(outPath, `${json}\n`, "utf8");
  }
  console.log(json);
}
