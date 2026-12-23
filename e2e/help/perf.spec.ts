// TC-PERF-HELP-001 (AC-U05-06): text within 100 ms of the trigger, no layout shift, no leak.
// Media first-frame time is not measured: HelpMedia is not wired into the tooltip yet.
import { expect, test } from "@playwright/test";

test("tier 2 text is fast, shifts nothing and does not grow the heap", async ({ page }) => {
  await page.goto("/");
  await page.locator('[data-locale="vi"]').focus();
  const cycle = () =>
    page.evaluate(async () => {
      const key = (k: string) => window.dispatchEvent(new KeyboardEvent("keydown", { key: k }));
      const start = performance.now();
      key("F1");
      while (!document.querySelector('[role="tooltip"] h4')) await new Promise(requestAnimationFrame);
      const ms = performance.now() - start;
      key("Escape");
      return ms;
    });

  await page.evaluate(() => {
    const w = window as unknown as { cls: number };
    w.cls = 0;
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) w.cls += (e as unknown as { value: number }).value;
    }).observe({ type: "layout-shift" });
  });
  const cdp = await page.context().newCDPSession(page);
  const heap = async () => {
    await cdp.send("HeapProfiler.collectGarbage");
    return (await cdp.send("Runtime.getHeapUsage")).usedSize;
  };

  for (let i = 0; i < 10; i++) await cycle(); // warm caches before the baseline
  const before = await heap();
  const times: number[] = [];
  for (let i = 0; i < 100; i++) times.push(await cycle());
  times.sort((a, b) => a - b);

  expect(times[94]).toBeLessThanOrEqual(100);
  expect((await heap()) - before).toBeLessThan(2 * 1024 * 1024);
  expect(await page.evaluate(() => (window as unknown as { cls: number }).cls)).toBe(0);
});
