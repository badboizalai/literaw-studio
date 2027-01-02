/**
 * Pure measurement and budget checks for SPEC-U08 (T-U08-15).
 * Shared by Playwright E2E specs and Tier B Windows benchmark scripts.
 */

export const BATCH_BUDGETS = {
  /** AC-U08-03 / TC-PERF-BAT-001 / TC-E2E-005: 200-sidecar sync p95 < 3 000 ms (Tier B SSD). */
  sync200P95MaxMs: 3_000,
  /** AC-U08-04 / TC-INT-BAT-003 / TC-E2E-005: undo 200-image batch < 3 000 ms. */
  undo200MaxMs: 3_000,
  /** AC-U08-16 / TC-INT-BAT-011 / TC-E2E-005: pause/cancel <= 2 000 ms; cancel p95 <= 200 ms. */
  pauseMaxMs: 2_000,
  cancelMaxMs: 2_000,
  cancelP95MaxMs: 200,
  /** AC-U08-03 / AC-U08-18 / TC-E2E-005 / TC-PERF-BAT-005: grid scroll >= 30 FPS, slider p95 <= 40 ms. */
  scrollMinFps: 30,
  sliderDuringExportP95MaxMs: 40,
  /** AC-U08-14 / TC-PERF-BAT-004: 100 portrait retouch -> export JPEG 2048 px <= 15 min (900 s). */
  retouch100ExportMaxS: 15 * 60,
  /** AC-U08-18 / TC-PERF-BAT-005: 100 x 24 MP JPEG q90 2048 px <= 6 min (360 s), peak RAM <= 2.5 GiB. */
  export100MaxS: 6 * 60,
  peakRamMaxBytes: Math.round(2.5 * 1024 ** 3),
} as const;

export interface BatchEvidence {
  sync200Ms?: readonly number[];
  undo200Ms?: number;
  pauseMs?: number;
  cancelMs?: number;
  cancelP95Ms?: number;
  scrollFps?: number;
  sliderDuringExportP95Ms?: number;
  retouch100ExportS?: number;
  export100S?: number;
  peakRamBytes?: number;
}

export interface BudgetViolation {
  metric: string;
  actual: number;
  limit: number;
  detail: string;
}

/** Nearest-rank 95th percentile without mutating `samples`. */
export function p95(samples: readonly number[]): number {
  if (!samples.length) throw new RangeError("p95 requires at least one sample");
  for (const value of samples) {
    if (!Number.isFinite(value) || value < 0) {
      throw new RangeError(`invalid non-negative finite sample: ${value}`);
    }
  }
  const sorted = [...samples].sort((a, b) => a - b);
  return sorted[Math.ceil(0.95 * sorted.length) - 1];
}

/** Average FPS from strictly increasing frame presentation timestamps in ms. */
export function fps(frameTimestampsMs: readonly number[]): number {
  if (frameTimestampsMs.length < 2) {
    throw new RangeError("fps requires at least two frame timestamps");
  }
  for (let i = 0; i < frameTimestampsMs.length; i += 1) {
    const t = frameTimestampsMs[i];
    if (!Number.isFinite(t) || t < 0) {
      throw new RangeError(`invalid frame timestamp at index ${i}: ${t}`);
    }
    if (i > 0 && t <= frameTimestampsMs[i - 1]) {
      throw new RangeError(`non-monotonic frame timestamp at index ${i}: ${t}`);
    }
  }
  const spanMs = frameTimestampsMs[frameTimestampsMs.length - 1] - frameTimestampsMs[0];
  return ((frameTimestampsMs.length - 1) * 1000) / spanMs;
}

/** Validate any supplied SPEC-U08 metrics against their hard NFR ceilings. */
export function checkBudgets(evidence: BatchEvidence): BudgetViolation[] {
  const violations: BudgetViolation[] = [];

  if (evidence.sync200Ms !== undefined) {
    const actual = p95(evidence.sync200Ms);
    if (actual >= BATCH_BUDGETS.sync200P95MaxMs) {
      violations.push({
        metric: "sync200P95Ms",
        actual,
        limit: BATCH_BUDGETS.sync200P95MaxMs,
        detail: "200-image sync p95 must be < 3 000 ms (AC-U08-03)",
      });
    }
  }

  if (evidence.undo200Ms !== undefined && evidence.undo200Ms >= BATCH_BUDGETS.undo200MaxMs) {
    violations.push({
      metric: "undo200Ms",
      actual: evidence.undo200Ms,
      limit: BATCH_BUDGETS.undo200MaxMs,
      detail: "200-image batch undo must be < 3 000 ms (AC-U08-04)",
    });
  }

  if (evidence.pauseMs !== undefined && evidence.pauseMs > BATCH_BUDGETS.pauseMaxMs) {
    violations.push({
      metric: "pauseMs",
      actual: evidence.pauseMs,
      limit: BATCH_BUDGETS.pauseMaxMs,
      detail: "export pause must complete <= 2 000 ms (AC-U08-16)",
    });
  }

  if (evidence.cancelMs !== undefined && evidence.cancelMs > BATCH_BUDGETS.cancelMaxMs) {
    violations.push({
      metric: "cancelMs",
      actual: evidence.cancelMs,
      limit: BATCH_BUDGETS.cancelMaxMs,
      detail: "export cancel must complete <= 2 000 ms (AC-U08-16)",
    });
  }

  if (evidence.cancelP95Ms !== undefined && evidence.cancelP95Ms > BATCH_BUDGETS.cancelP95MaxMs) {
    violations.push({
      metric: "cancelP95Ms",
      actual: evidence.cancelP95Ms,
      limit: BATCH_BUDGETS.cancelP95MaxMs,
      detail: "export cancel p95 target is <= 200 ms (AC-U08-16)",
    });
  }

  if (evidence.scrollFps !== undefined && evidence.scrollFps < BATCH_BUDGETS.scrollMinFps) {
    violations.push({
      metric: "scrollFps",
      actual: evidence.scrollFps,
      limit: BATCH_BUDGETS.scrollMinFps,
      detail: "grid scroll must stay >= 30 FPS during batch work (AC-U08-03, AC-U08-18)",
    });
  }

  if (
    evidence.sliderDuringExportP95Ms !== undefined &&
    evidence.sliderDuringExportP95Ms > BATCH_BUDGETS.sliderDuringExportP95MaxMs
  ) {
    violations.push({
      metric: "sliderDuringExportP95Ms",
      actual: evidence.sliderDuringExportP95Ms,
      limit: BATCH_BUDGETS.sliderDuringExportP95MaxMs,
      detail: "primary image slider p95 must stay <= 40 ms during export (AC-U08-18)",
    });
  }

  if (
    evidence.retouch100ExportS !== undefined &&
    evidence.retouch100ExportS > BATCH_BUDGETS.retouch100ExportMaxS
  ) {
    violations.push({
      metric: "retouch100ExportS",
      actual: evidence.retouch100ExportS,
      limit: BATCH_BUDGETS.retouch100ExportMaxS,
      detail: "100 portrait retouch + export must complete <= 15 min (AC-U08-14)",
    });
  }

  if (evidence.export100S !== undefined && evidence.export100S > BATCH_BUDGETS.export100MaxS) {
    violations.push({
      metric: "export100S",
      actual: evidence.export100S,
      limit: BATCH_BUDGETS.export100MaxS,
      detail: "100 x 24 MP JPEG 2048 px export must complete <= 6 min (AC-U08-18)",
    });
  }

  if (
    evidence.peakRamBytes !== undefined &&
    evidence.peakRamBytes > BATCH_BUDGETS.peakRamMaxBytes
  ) {
    violations.push({
      metric: "peakRamBytes",
      actual: evidence.peakRamBytes,
      limit: BATCH_BUDGETS.peakRamMaxBytes,
      detail: "peak working set must stay <= 2.5 GiB during batch export (AC-U08-18)",
    });
  }

  return violations;
}

/** Return any forbidden Unicode paths, filenames, or group labels found in log text (TC-E2E-018 / REQ-U08-27). */
export function scanLogsForLeaks(logText: string, forbiddenTokens: readonly string[]): string[] {
  const normalized = logText.normalize("NFC");
  return forbiddenTokens.filter((token) => token.length > 0 && normalized.includes(token.normalize("NFC")));
}
