// TC-PERF-LIB-006 (SPEC-U02 AC-U02-23): 500 folder opens over 5 folders of 200–2,000 images.
// shortcut: JS heap of the web build with a stand-in core, not the working set of the Windows app;
// long tasks include the stand-in's own page generation.
import { expect, test } from "@playwright/test";
import { openApp } from "./core";

const sizes = [200, 500, 1000, 1500, 2000];
const OPENS = Number(process.env.SOAK_OPENS ?? 500);

test("TC-PERF-LIB-006 heap stays flat and the UI has no long task", async ({ page }) => {
  test.setTimeout(30 * 60_000);
  await openApp(page, sizes.map((count, i) => ({ path: `/soak/${i}`, count })));
  const cdp = await page.context().newCDPSession(page);
  const heap = async () => {
    await cdp.send("HeapProfiler.collectGarbage");
    return (await cdp.send("Runtime.getHeapUsage")).usedSize;
  };
  await page.evaluate(() => {
    const long: number[] = [];
    Object.assign(window, { __long: long });
    new PerformanceObserver((list) => long.push(...list.getEntries().map((e) => e.duration))).observe({ type: "longtask" });
  });
  const open = async (i: number) => {
    await page.locator("[data-open-folder]").click();
    await expect(page.locator("html")).toHaveAttribute("data-loaded", String(i + 1)); // every page served
    await expect(page.getByRole("gridcell").first().locator("img")).toHaveAttribute("src", new RegExp(`/f${i % 5}i0/`));
  };
  let base = 0;
  for (let i = 0; i < OPENS; i++) {
    await open(i);
    // Compare folders of the same size: opens 10 and 500 both show the 2,000-image folder.
    if (i === 9) base = await heap();
  }
  const end = await heap();
  const long = await page.evaluate(() => (window as unknown as { __long: number[] }).__long);
  console.log(JSON.stringify({ opens: OPENS, baseBytes: base, endBytes: end, longTasks: long.length, maxMs: Math.max(0, ...long) }));
  expect(end / base).toBeLessThan(1.05);
  expect(long.filter((ms) => ms > 50)).toEqual([]);
});
