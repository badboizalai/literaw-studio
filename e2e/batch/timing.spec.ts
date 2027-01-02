import { expect, test } from "@playwright/test";
import {
  BATCH_BUDGETS,
  checkBudgets,
  fps,
  p95,
  scanLogsForLeaks,
} from "../../tools/bench/batch/timing";

// TC-E2E-005 — five sync runs use the slowest sample as nearest-rank p95.
test("sync p95 includes the fifth run and does not reorder the evidence", () => {
  const ms = [3050, 1200, 1750, 1600, 2000];
  expect(p95(ms)).toBe(3050);
  expect(ms[0]).toBe(3050);
});

// TC-PERF-BAT-005 — absence of frames must not pass a latency budget.
test("rejects missing and invalid samples", () => {
  for (const ms of [[], [NaN], [Infinity], [-1]]) {
    expect(() => p95(ms)).toThrow();
  }
  expect(p95(Array.from({ length: 20 }, (_, i) => 22 - i))).toBe(21);
});

// TC-E2E-005, TC-PERF-BAT-005 — scroll FPS rejects empty/non-monotonic traces and computes average FPS.
test("computes scroll FPS and rejects invalid frame timestamps", () => {
  for (const frames of [[], [100], [100, 100], [200, 100], [0, NaN]]) {
    expect(() => fps(frames)).toThrow();
  }
  // 31 frames over 1000 ms => 30 intervals/s => 30 FPS.
  const frames = Array.from({ length: 31 }, (_, i) => i * (1000 / 30));
  expect(fps(frames)).toBeCloseTo(30, 5);
});

// TC-E2E-005, TC-PERF-BAT-004, TC-PERF-BAT-005 — budget gate catches every SPEC-U08 NFR breach.
test("validates SPEC-U08 batch, export, retouch, and UI responsiveness budgets", () => {
  const passing = {
    sync200Ms: [1800, 2100, 2400, 2600, 2850],
    undo200Ms: 1400,
    pauseMs: 850,
    cancelMs: 600,
    cancelP95Ms: 180,
    scrollFps: 42,
    sliderDuringExportP95Ms: 34,
    retouch100ExportS: 720,
    export100S: 295,
    peakRamBytes: Math.round(2.1 * 1024 ** 3),
  };
  expect(checkBudgets(passing)).toEqual([]);

  const failing = {
    sync200Ms: [1800, 2100, 2400, 2600, 3000],
    undo200Ms: 3000,
    pauseMs: 2001,
    cancelMs: 2001,
    cancelP95Ms: 201,
    scrollFps: 29.9,
    sliderDuringExportP95Ms: 40.1,
    retouch100ExportS: BATCH_BUDGETS.retouch100ExportMaxS + 1,
    export100S: BATCH_BUDGETS.export100MaxS + 1,
    peakRamBytes: BATCH_BUDGETS.peakRamMaxBytes + 1,
  };
  const violations = checkBudgets(failing);
  expect(violations.map((v) => v.metric)).toEqual([
    "sync200P95Ms",
    "undo200Ms",
    "pauseMs",
    "cancelMs",
    "cancelP95Ms",
    "scrollFps",
    "sliderDuringExportP95Ms",
    "retouch100ExportS",
    "export100S",
    "peakRamBytes",
  ]);
});

// TC-E2E-018 — Unicode paths, filenames, and user-entered group names must never appear in logs.
test("detects Unicode path, filename, and group name leaks in app logs", () => {
  const cleanLog = '{"level":"info","jobId":"j_1","kind":"batch.sync","ok":200,"elapsedMs":1820}\n';
  const forbidden = [
    "Ảnh cưới",
    "Chị Hạnh & Anh Minh",
    "IMG 001.RAF",
    "Cô dâu",
  ];
  expect(scanLogsForLeaks(cleanLog, forbidden)).toEqual([]);

  const leakyLog =
    cleanLog +
    '{"level":"warn","msg":"failed to read D:\\\\Ảnh cưới\\\\Chị Hạnh & Anh Minh\\\\IMG 001.RAF"}\n';
  expect(scanLogsForLeaks(leakyLog, forbidden)).toEqual([
    "Ảnh cưới",
    "Chị Hạnh & Anh Minh",
    "IMG 001.RAF",
  ]);
});
