import assert from "node:assert/strict";
import test from "node:test";
import { firstTileMs, ledgerDelta, p95, presentFps, surfaceUiP95 } from "./metrics.mjs";

// TC-PERF-VIEW-001
test("PresentMon lower-tail FPS ignores dropped rows and isolates one swap chain", () => {
  const csv = [
    "Application,ProcessID,SwapChainAddress,Dropped,MsBetweenDisplayChange",
    ...Array.from({ length: 19 }, () => "msedgewebview2.exe,12,0x42,0,16"),
    "msedgewebview2.exe,12,0x42,0,25",
    "msedgewebview2.exe,12,0x42,0,30",
    "msedgewebview2.exe,12,0x42,1,200",
    "msedgewebview2.exe,12,0x43,0,200",
    "msedgewebview2.exe,99,0x42,0,200",
  ].join("\r\n");
  assert.deepEqual(presentFps(csv, 12, "0x42"), { samples: 21, dropped: 1, fpsP5: 40 });
  assert.throws(() => presentFps(csv, 99, "0x90"), /display intervals/);
});

// TC-PERF-VIEW-002
test("p95 uses nearest rank and refuses missing or invalid latency samples", () => {
  const sample = [400, ...Array(47).fill(80), 200, 300];
  assert.equal(p95(sample), 200);
  assert.equal(sample[0], 400);
  for (const bad of [[], [NaN], [-1]]) assert.throws(() => p95(bad), /samples/);
});

// TC-PERF-VIEW-003
test("UI cost requires 300 distinct drawn frames near the target dimensions", () => {
  const frames = Array.from({ length: 300 }, (_, gen) => ({
    gen, width: 2500, height: 1440, uiMs: gen < 285 ? 4 : 40,
  }));
  assert.equal(surfaceUiP95(frames), 4);
  assert.throws(() => surfaceUiP95(frames.slice(1)), /300/);
  assert.throws(() => surfaceUiP95(frames.map((f) => ({ ...f, gen: 1 }))), /300/);
  assert.throws(() => surfaceUiP95(frames.map((f) => ({ ...f, width: 1500 }))), /300/);
});

// TC-PERF-VIEW-004
test("ledger delta retains a signed change and peak from observed Before snapshots", () => {
  assert.equal(ledgerDelta({ vramUsedMb: 100 }, [{ vramUsedMb: 130 }, { vramUsedMb: 120 }]), 30);
  assert.equal(ledgerDelta({ vramUsedMb: 100 }, [{ vramUsedMb: 90 }]), -10);
  assert.throws(() => ledgerDelta({ vramUsedMb: 100 }, []), /snapshots/);
});

// TC-PERF-PYR-002
test("first L0 evidence requires a newly drawn After tile from the active session", () => {
  const tile = { sessionId: "a", gen: 21, level: 0, roi: { x: 0, y: 0, w: 512, h: 512 }, drawnAt: 145 };
  const distractors = [
    { ...tile, gen: 20 },
    { ...tile, drawnAt: 99 },
    { ...tile, sessionId: "b" },
    { ...tile, variant: "before" },
    { ...tile, level: 1 },
    { ...tile, roi: null },
  ];
  assert.equal(firstTileMs(distractors, "a", 20, 100), null);
  assert.equal(firstTileMs([...distractors, tile], "a", 20, 100), 45);
});
