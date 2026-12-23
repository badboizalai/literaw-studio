// UI share of a slider drag on mock IPC with 120 bound controls (TC-PERF-DEVUI-001, -003; REQ-U03-05, -31).
// Run: pnpm --dir ui exec vitest bench --run --reporter=verbose bench/develop/commit.bench.ts
// It runs in jsdom: no layout, paint or real IPC. The animation frame fires right after the input
// event, as Chromium aligns pointermove with it, so waiting for a frame is not counted.
import { flushSync } from "svelte";
import { toStore } from "svelte/store";
import { expect, it } from "vitest";
import type { ParamMeta } from "../../src/lib/ipc/bindings";
import { mockInvoke } from "../../src/lib/ipc/mock";
import { ParamCommitter } from "../../src/lib/develop/params/commit";
import { DevelopParamStore } from "../../src/lib/develop/params/paramStore.svelte";
import rawJson from "../../tests/fixtures/param_catalog.raw.json";

const catalog = rawJson as unknown as ParamMeta[];
const EV = "/exposure/ev";

function report(name: string, samples: number[]): number {
  samples.sort((a, b) => a - b);
  const at = (p: number) => samples[Math.ceil(p * samples.length) - 1];
  console.log(`${name}: n=${samples.length} p50=${at(0.5).toFixed(3)} p95=${at(0.95).toFixed(3)} max=${at(1).toFixed(3)} ms`);
  return at(0.95);
}

function setup() {
  const core = { params: {} as unknown, version: 1, sentAt: 0 };
  mockInvoke({
    dev_get_params: () => ({ params: core.params, paramsVersion: core.version, sourceKind: "raw" }),
    dev_set_params: () => {
      core.sentAt = performance.now();
      return { paramsVersion: ++core.version };
    },
  });
  const store = new DevelopParamStore("s1", catalog);
  const format = new Intl.NumberFormat("vi", { maximumFractionDigits: 2 });
  const labels: string[] = [];
  [...catalog, ...catalog].slice(0, 120).forEach((m, i) =>
    toStore(() => store.get(m.path)).subscribe((v) => {
      labels[i] = typeof v === "number" ? format.format(v) : String(v);
    }),
  );
  flushSync();
  return { core, store };
}

it("input -> IPC p95 <= 4 ms", async () => {
  const { core, store } = setup();
  const frames: Array<() => void> = [];
  const committer = new ParamCommitter(store, (cb) => frames.push(cb));
  const drag = committer.begin(EV);
  const samples: number[] = [];
  for (let i = 0; i < 1000; i++) {
    const t0 = performance.now();
    committer.push(EV, (i % 500) / 100, drag);
    flushSync();
    frames.splice(0).forEach((cb) => cb());
    await new Promise((r) => setTimeout(r));
    samples.push(core.sentAt - t0);
  }
  await committer.end(drag);
  expect(report("input -> IPC", samples)).toBeLessThanOrEqual(4);
});

it("120 controls after undo p95 <= 16 ms", async () => {
  const { core, store } = setup();
  const numeric = catalog.filter((m) => typeof m.default === "number").slice(0, 30);
  const samples: number[] = [];
  for (let i = 1; i <= 100; i++) {
    const params: Record<string, unknown> = {};
    for (const m of numeric) {
      const keys = m.path.split("/").slice(1);
      const leaf = keys.pop() as string;
      let node = params;
      for (const k of keys) node = (node[k] ??= {}) as Record<string, unknown>;
      node[leaf] = (m.default as number) + i;
    }
    core.params = params;
    const t0 = performance.now();
    await store.onParamsChanged({ sessionId: "s1", version: ++core.version, source: "undo" });
    flushSync();
    samples.push(performance.now() - t0);
  }
  expect(report("undo -> 120 controls", samples)).toBeLessThanOrEqual(16);
});
