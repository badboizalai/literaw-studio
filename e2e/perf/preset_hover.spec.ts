// SPEC-L01 TC-PERF-PRESET-002 (REQ-L01-18, REQ-L01-19, AC-L01-11): rê chuột qua 20 preset liên tiếp,
// p95 từ lúc chuột vào tới `dev://preview-frame` đầu tiên ở L3 hoặc thô hơn ≤ 150 ms (Tier B, ảnh 24MP);
// thumbnail 256 px ≤ 150 ms mỗi preset.
// Cần app Tauri đang chạy, đã mở ảnh 24MP và mở danh sách preset (T-L01-12): đặt LITERAW_E2E_URL.
// Chuỗi nặng (plan §6: LUT 65³ + glow): chọn thư mục preset có đủ hai phần này trước khi đo.
import { expect, test } from "@playwright/test";

const BUDGET_MS = 150;
const PRESETS = 20;
/** Chờ rê chuột phía UI (plan §2.4), không tính vào ngân sách render. */
const DEBOUNCE_MS = 60;

const p95 = (ms: number[]) => [...ms].sort((a, b) => a - b)[Math.floor(ms.length * 0.95)];

test("rê chuột lên preset → frame đầu p95 trong budget", async ({ page }) => {
  test.skip(!process.env.LITERAW_E2E_URL, "cần LITERAW_E2E_URL (app đang chạy, đã mở ảnh)");
  await page.goto(process.env.LITERAW_E2E_URL!);

  const options = page.getByRole("listbox").getByRole("option");
  expect(await options.count()).toBeGreaterThanOrEqual(PRESETS);

  await page.evaluate(async () => {
    const w = window as unknown as {
      __TAURI_INTERNALS__: {
        invoke: (cmd: string, args: unknown) => Promise<unknown>;
        transformCallback: (cb: (e: { payload: { level: number; variant?: string } }) => void) => number;
      };
      previewFrames: number[];
    };
    w.previewFrames = [];
    const handler = w.__TAURI_INTERNALS__.transformCallback(({ payload }) => {
      if (payload.level >= 3 && payload.variant !== "before") w.previewFrames.push(performance.now());
    });
    await w.__TAURI_INTERNALS__.invoke("plugin:event|listen", {
      event: "dev://preview-frame",
      target: { kind: "Any" },
      handler,
    });
  });

  const hover: number[] = [];
  for (let i = 0; i < PRESETS; i++) {
    await options.nth(i).scrollIntoViewIfNeeded();
    const start = await page.evaluate(() => {
      (window as unknown as { previewFrames: number[] }).previewFrames = [];
      return performance.now();
    });
    await options.nth(i).hover();
    const frame = await page.waitForFunction(
      () => (window as unknown as { previewFrames: number[] }).previewFrames[0],
    );
    hover.push(((await frame.jsonValue()) as number) - start - DEBOUNCE_MS);
  }
  expect(p95(hover)).toBeLessThanOrEqual(BUDGET_MS);
});

test("thumbnail preset p95 trong budget", async ({ page }) => {
  test.skip(!process.env.LITERAW_E2E_URL, "cần LITERAW_E2E_URL (app đang chạy, đã mở ảnh)");
  await page.goto(process.env.LITERAW_E2E_URL!);

  const images = page.getByRole("listbox").getByRole("img");
  const urls = await images.evaluateAll((all) => all.map((img) => (img as HTMLImageElement).src));
  expect(urls.length).toBeGreaterThanOrEqual(PRESETS);

  // Tải lần lượt với Amount chưa có trong cache để đo render, không đo cache.
  const ms = await page.evaluate(async (all) => {
    const out: number[] = [];
    for (const src of all) {
      const url = new URL(src);
      url.searchParams.set("a", String(1 + Math.floor(Math.random() * 199)));
      const img = new Image();
      const start = performance.now();
      img.src = url.href;
      await img.decode();
      out.push(performance.now() - start);
      // Ô giữ chỗ SVG không phải thumbnail.
      if (Math.max(img.naturalWidth, img.naturalHeight) !== 256) throw new Error("placeholder");
    }
    return out;
  }, urls.slice(0, PRESETS));
  expect(p95(ms)).toBeLessThanOrEqual(BUDGET_MS);
});
