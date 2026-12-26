// TC-PERF-GUIDE-001 / -002 (AC-U06-03, -06) in the browser, on the production build.
// shortcut: the CI runner, not a Tier B/C PC; those measurements are manual (verification.md).
import { expect, test, type Page } from "@playwright/test";

/** Milliseconds from the open request until the heading has the focus. */
const openTime = (page: Page, ref: string) =>
  page.evaluate(async (ref) => {
    const id = ref.split("#")[1];
    const start = performance.now();
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor: ref } }));
    while (document.activeElement?.id !== id) await new Promise(requestAnimationFrame);
    return performance.now() - start;
  }, ref);

const p95 = (times: number[]) => times.toSorted((a, b) => a - b)[Math.ceil(times.length * 0.95) - 1];

// TC-PERF-GUIDE-001
test("opening the guide meets its time and memory budgets", async ({ page }) => {
  const first: number[] = [];
  for (let i = 0; i < 10; i++) {
    await page.goto("/");
    await page.locator("[data-guide]").waitFor();
    first.push(await openTime(page, "03-chinh-sua-co-ban#tong"));
  }
  expect(p95(first)).toBeLessThanOrEqual(300);

  await page.goto("/");
  await page.locator("[data-guide]").waitFor();
  const cdp = await page.context().newCDPSession(page);
  const heap = async () => {
    await cdp.send("HeapProfiler.collectGarbage");
    return (await cdp.send("Runtime.getHeapUsage")).usedSize;
  };
  const before = await heap();
  const refs = ["03-chinh-sua-co-ban#tong", "04-mau-sac-hsl-color-grading#duong-cong"];
  for (const ref of refs) await openTime(page, ref);
  const loaded: number[] = [];
  for (let i = 0; i < 40; i++) loaded.push(await openTime(page, refs[i % 2]));
  expect(p95(loaded)).toBeLessThanOrEqual(100);
  expect((await heap()) - before).toBeLessThanOrEqual(25 * 1024 * 1024);
});

// TC-PERF-GUIDE-002; load and query cost without the DOM are in ui/bench/guide/search.bench.ts.
test("each typed prefix is answered within 100 ms of the debounce, with no long task", async ({ page }) => {
  await page.goto("/");
  await openTime(page, "00-gioi-thieu#ve-app");
  const { times, long } = await page.evaluate(async () => {
    const input = document.querySelector<HTMLInputElement>('[data-guide-search] [role="combobox"]')!;
    const status = document.querySelector('[data-guide-search] [aria-live="polite"]')!;
    const frame = () => new Promise(requestAnimationFrame);
    const ask = async (text: string) => {
      const start = performance.now();
      input.value = text;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      await frame(); // the old count is cleared
      while (!status.textContent?.trim()) await frame();
      return performance.now() - start - 80;
    };
    await ask("x"); // loads the index
    let long = 0;
    const observer = new PerformanceObserver((list) => (long += list.getEntries().length));
    observer.observe({ type: "longtask" });
    const times: number[] = [];
    const query = "can bang trang";
    for (let i = 1; i <= query.length; i++) {
      if (query[i - 1] !== " ") times.push(await ask(query.slice(0, i)));
    }
    observer.disconnect();
    return { times, long };
  });
  expect(p95(times)).toBeLessThanOrEqual(100);
  expect(long).toBe(0);
});
