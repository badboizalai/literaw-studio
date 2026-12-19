/**
 * 60 Hz synthetic input driver (`gen` + `t_in = performance.now()`),
 * next-rAF `t_present` timestamping, and 1 Hz process memory/CPU sampler via Tauri command.
 */

import { invoke } from "@tauri-apps/api/core";
import type { InputEvent, MemorySample } from "./stats";

export interface InputDispatchFn {
  (gen: number, isFinal: boolean): Promise<void> | void;
}

export interface InputDriverOptions {
  rateHz: number;
  totalInputs: number;
  dispatch: InputDispatchFn;
  onProgress?: (sent: number, total: number) => void;
}

/**
 * Emits `totalInputs` monotonic `gen` events at `rateHz` (default 60 Hz)
 * and records `t_in = performance.now()` for each input.
 */
export async function runInputDriver(
  opts: InputDriverOptions,
  signal?: AbortSignal,
): Promise<InputEvent[]> {
  const events: InputEvent[] = [];
  const intervalMs = opts.rateHz > 0 ? 1000 / opts.rateHz : 0;
  const tStart = performance.now();

  for (let gen = 1; gen <= opts.totalInputs; gen++) {
    if (signal?.aborted) break;

    const targetTime = tStart + (gen - 1) * intervalMs;
    const waitMs = targetTime - performance.now();
    if (waitMs > 1) {
      await new Promise<void>((resolve) => setTimeout(resolve, Math.floor(waitMs)));
    }
    if (signal?.aborted) break;

    const tIn = performance.now();
    events.push({ gen, tIn });
    const isFinal = gen === opts.totalInputs;
    await opts.dispatch(gen, isFinal);
    opts.onProgress?.(gen, opts.totalInputs);
  }

  return events;
}

/**
 * Resolves on the next `requestAnimationFrame` callback with `performance.now()`
 * approximating compositor presentation time (`plan.md` §2.4).
 */
export function waitNextRaf(): Promise<number> {
  return new Promise((resolve) => {
    requestAnimationFrame(() => {
      resolve(performance.now());
    });
  });
}

export interface RustMetricsResponse {
  app_mb: number;
  webview_mb: number;
  total_mb: number;
  cpu_app_pct?: number;
  cpu_webview_pct?: number;
  cpu_total_pct?: number;
}

/**
 * Polls Rust command `spike_sample_metrics` (backed by Windows `Get-Counter`) at 1 Hz.
 * Gracefully degrades to no-op samples if running outside Tauri or command is unavailable.
 */
export class ProcessMetricsSampler {
  private readonly samples: MemorySample[] = [];
  private timer: ReturnType<typeof setInterval> | null = null;

  start(intervalMs = 1000): void {
    this.stop();
    this.samples.length = 0;
    const poll = async () => {
      try {
        const res = await invoke<RustMetricsResponse>("spike_sample_metrics");
        this.samples.push({
          timestampMs: performance.now(),
          appMb: res.app_mb,
          webviewMb: res.webview_mb,
          totalMb: res.total_mb,
          cpuAppPct: res.cpu_app_pct,
          cpuWebviewPct: res.cpu_webview_pct,
          cpuTotalPct: res.cpu_total_pct,
        });
      } catch {
        // Outside Tauri host or command not yet wired; keep running without throwing.
      }
    };
    void poll();
    this.timer = setInterval(() => {
      void poll();
    }, intervalMs);
  }

  stop(): MemorySample[] {
    if (this.timer !== null) {
      clearInterval(this.timer);
      this.timer = null;
    }
    return [...this.samples];
  }
}
