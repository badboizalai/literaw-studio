// TC-PERF-XMP-001: the UI keeps drawing while a batch of 100 `.xmp` files is imported.
import { expect, test } from "@playwright/test";
import vi from "../../../locales/vi.json" with { type: "json" };
import { openDevelop } from "../../../e2e/help/develop";

// NFR-004, Tier B.
const FRAME_BUDGET_MS = 33;

test("frame time stays within NFR-004 during a 100-file batch", async ({ page }) => {
  await openDevelop(page);
  await page.evaluate(() => {
    const internals = (window as unknown as { __TAURI_INTERNALS__: {
      invoke: (command: string, args: unknown) => Promise<unknown>;
      convertFileSrc: (path: string) => string;
      transformCallback: (callback: (event: unknown) => void) => number;
    } }).__TAURI_INTERNALS__;
    const invoke = internals.invoke;
    const callbacks: ((event: unknown) => void)[] = [];
    const handlers = new Map<string, number>();
    const emit = (event: string, payload: unknown) =>
      callbacks[handlers.get(event)!]!({ event, id: 1, payload });
    const report = {
      mapped: [{ crs: "Exposure2012", value: "0.5", groupKey: "common.xmp_import.field.basic" }],
      approximated: [], unsupported: [], unknown: [], clamped: [], invalid: [], info: [],
      coverage: 1, accuracy: "normal",
    };
    const items = Array.from({ length: 100 }, (_, i) => ({ fileName: `p${i}.xmp`, status: "imported", report }));
    internals.transformCallback = (callback) => callbacks.push(callback) - 1;
    internals.convertFileSrc = (path) => `/${path}`;
    internals.invoke = async (command, args) => {
      switch (command) {
        case "plugin:event|listen": {
          const { event, handler } = args as { event: string; handler: number };
          handlers.set(event, handler);
          return 1;
        }
        case "plugin:dialog|open":
          return "/presets";
        case "preset_import_xmp_batch": {
          // One progress event per file over about 2 s, inside the 3 s batch budget.
          let done = 0;
          const timer = setInterval(() => {
            done += 1;
            emit("job://progress", { jobId: "job-xmp", kind: "preset.import_xmp", done, total: 100 });
            if (done < 100) return;
            clearInterval(timer);
            emit("job://done", { jobId: "job-xmp" });
          }, 20);
          return "job-xmp";
        }
        case "preset_import_xmp_batch_result":
          return { summary: { ok: 100, duplicates: 0, failed: 0, meanCoverage: 1 }, items };
        default:
          return invoke(command, args);
      }
    };
  });

  await page.getByRole("button", { name: vi.common.xmp_import.report.folder }).click();
  await page.evaluate(() => {
    const frames: number[] = [];
    let last = performance.now();
    const tick = (now: number) => {
      frames.push(now - last);
      last = now;
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    (window as unknown as { frames_ms: number[] }).frames_ms = frames;
  });
  await page.getByRole("button", { name: vi.common.xmp_import.report.keep_both }).click();
  const report = page.getByRole("dialog", { name: vi.common.xmp_import.report.title });
  await expect(report.getByText("p99.xmp", { exact: true })).toBeVisible({ timeout: 15_000 });

  const frames = await page.evaluate(() => (window as unknown as { frames_ms: number[] }).frames_ms);
  const sorted = [...frames].sort((a, b) => a - b);
  const p95 = sorted[Math.ceil(sorted.length * 0.95) - 1]!;
  console.log(`xmp batch: ${frames.length} frames, p95 ${p95.toFixed(1)} ms, max ${sorted.at(-1)!.toFixed(1)} ms`);
  expect(frames.length).toBeGreaterThan(60);
  expect(p95).toBeLessThanOrEqual(FRAME_BUDGET_MS);
});
