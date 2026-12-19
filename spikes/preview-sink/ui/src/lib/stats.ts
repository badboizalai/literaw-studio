/**
 * Benchmark statistics: percentiles, input<->frame coalescing match, display FPS,
 * REQ-F02-10 1% error validity rule, and memory growth metrics.
 */

export interface StageDist {
  n: number;
  p50: number;
  p95: number;
  p99: number;
  max: number;
}

export interface InputEvent {
  gen: number;
  tIn: number;
}

export interface PresentedFrame {
  gen: number;
  tPresent: number;
}

export interface MatchedInputsResult {
  totalInputs: number;
  matchedInputs: number;
  coalescedInputs: number;
  coverageRatio: number;
  e2eSamplesMs: number[];
}

export interface DisplayFpsSummary {
  median: number;
  p5: number;
}

export interface MemorySample {
  timestampMs: number;
  appMb: number;
  webviewMb: number;
  totalMb: number;
  cpuAppPct?: number;
  cpuWebviewPct?: number;
  cpuTotalPct?: number;
}

export interface MemorySummary {
  baseline_mb: number;
  peak_mb: number;
  delta_vs_baseline_mb: number;
  growth_pct: number;
}

/**
 * Matches `telemetry.rs::percentile_sorted` (`ceil((n - 1) * p)`).
 */
export function percentileSorted(sorted: readonly number[], p: number): number {
  if (sorted.length === 0) return 0;
  const last = sorted.length - 1;
  const idx = Math.min(last, Math.max(0, Math.ceil(last * p)));
  return sorted[idx];
}

export function computeDist(samplesMs: readonly number[]): StageDist | null {
  if (samplesMs.length === 0) return null;
  const sorted = [...samplesMs].sort((a, b) => a - b);
  const n = sorted.length;
  return {
    n,
    p50: percentileSorted(sorted, 0.5),
    p95: percentileSorted(sorted, 0.95),
    p99: percentileSorted(sorted, 0.99),
    max: sorted[n - 1],
  };
}

/**
 * Pairs each input `{ gen, tIn }` with the earliest presented frame having `frame.gen >= input.gen`
 * (per `plan.md` §2.4 and `AC-F02-02`).
 */
export function matchInputsToFrames(
  inputs: readonly InputEvent[],
  frames: readonly PresentedFrame[],
): MatchedInputsResult {
  const e2eSamplesMs: number[] = [];
  let frameIdx = 0;

  for (const input of inputs) {
    while (frameIdx < frames.length && frames[frameIdx].gen < input.gen) {
      frameIdx++;
    }
    if (frameIdx < frames.length) {
      const e2e = Math.max(0, frames[frameIdx].tPresent - input.tIn);
      e2eSamplesMs.push(e2e);
    }
  }

  const distinctPresentedGens = new Set(frames.map((f) => f.gen)).size;
  const coalescedInputs = Math.max(0, inputs.length - distinctPresentedGens);
  const coverageRatio = inputs.length > 0 ? e2eSamplesMs.length / inputs.length : 1;

  return {
    totalInputs: inputs.length,
    matchedInputs: e2eSamplesMs.length,
    coalescedInputs,
    coverageRatio,
    e2eSamplesMs,
  };
}

/**
 * Counts newly presented frames (strictly increasing `gen`) per 1-second bucket
 * and returns median and p5 FPS (`plan.md` §2.4).
 */
export function computeDisplayFps(frames: readonly PresentedFrame[]): DisplayFpsSummary {
  if (frames.length === 0) {
    return { median: 0, p5: 0 };
  }

  const t0 = frames[0].tPresent;
  const buckets = new Map<number, number>();
  let lastGen = -1;
  let maxBucket = 0;

  for (const frame of frames) {
    if (frame.gen <= lastGen) continue;
    lastGen = frame.gen;
    const bucket = Math.max(0, Math.floor((frame.tPresent - t0) / 1000));
    if (bucket > maxBucket) maxBucket = bucket;
    buckets.set(bucket, (buckets.get(bucket) ?? 0) + 1);
  }

  const counts: number[] = [];
  for (let b = 0; b <= maxBucket; b++) {
    counts.push(buckets.get(b) ?? 0);
  }
  counts.sort((a, b) => a - b);

  return {
    median: percentileSorted(counts, 0.5),
    p5: percentileSorted(counts, 0.05),
  };
}

/**
 * REQ-F02-10 validity rule: false if > 1% of attempted frames were dropped due to errors.
 */
export function isRunValid(framesPresented: number, framesDroppedError: number): boolean {
  const attempted = framesPresented + framesDroppedError;
  if (attempted <= 0) return true;
  return framesDroppedError * 100 <= attempted;
}

export function computeMemSummary(
  samples: readonly MemorySample[],
  baselineMbOverride?: number,
): MemorySummary {
  if (samples.length === 0) {
    return {
      baseline_mb: baselineMbOverride ?? 0,
      peak_mb: baselineMbOverride ?? 0,
      delta_vs_baseline_mb: 0,
      growth_pct: 0,
    };
  }
  const first = samples[0].totalMb;
  const last = samples[samples.length - 1].totalMb;
  const baseline = baselineMbOverride ?? first;
  let peak = 0;
  for (const s of samples) {
    if (s.totalMb > peak) peak = s.totalMb;
  }
  const growthPct = first > 0 ? ((last - first) / first) * 100 : 0;
  return {
    baseline_mb: Number(baseline.toFixed(2)),
    peak_mb: Number(peak.toFixed(2)),
    delta_vs_baseline_mb: Number((peak - baseline).toFixed(2)),
    growth_pct: Number(growthPct.toFixed(2)),
  };
}
