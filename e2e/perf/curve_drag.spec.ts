// SPEC-P06 TC-PERF-CRV-002 (REQ-P06-15, AC-P06-12): kéo 1 điểm curve 60 lần/s trong 5 s,
// p95 khoảng cách giữa các frame ≤ 16 / 33 / 60 ms (Tier A / B / C; mặc định B).
// Cần app đang chạy có màn Develop (Tauri dev hoặc web preview có IPC): đặt LITERAW_E2E_URL.
import { expect, test } from "@playwright/test";

const BUDGET_MS: Record<string, number> = { A: 16, B: 33, C: 60 };
const tier = process.env.LITERAW_BENCH_TIER ?? "B";

test("kéo điểm curve → frame p95 trong budget", async ({ page }) => {
  test.skip(!process.env.LITERAW_E2E_URL, "cần LITERAW_E2E_URL (app đang chạy với màn Develop)");
  await page.goto(process.env.LITERAW_E2E_URL!);

  const point = page.locator('[data-graph] [data-point]').nth(1);
  const box = await point.boundingBox();
  expect(box).not.toBeNull();
  const { x, y } = { x: box!.x + box!.width / 2, y: box!.y + box!.height / 2 };

  await page.mouse.move(x, y);
  await page.mouse.down();
  // Đo song song với lúc kéo: không await ở đây, chỉ lấy kết quả sau khi kéo xong.
  const measuring = page.evaluate(async () => {
    const stamps: number[] = [];
    const end = performance.now() + 5000;
    await new Promise<void>((resolve) => {
      const tick = () => {
        stamps.push(performance.now());
        if (performance.now() < end) requestAnimationFrame(tick);
        else resolve();
      };
      requestAnimationFrame(tick);
    });
    return stamps.slice(1).map((t, i) => t - stamps[i]);
  });
  // Di chuyển chuột ~60 lần/s trong 5 s; mỗi lần đẩy một bước nhỏ.
  for (let i = 0; i < 300; i++) {
    await page.mouse.move(x + (i % 2) * 2, y - (i % 2) * 2);
    await page.waitForTimeout(16);
  }
  await page.mouse.up();
  const frames = await measuring;

  const sorted = [...frames].sort((a, b) => a - b);
  const p95 = sorted[Math.floor(sorted.length * 0.95)];
  expect(p95).toBeLessThanOrEqual(BUDGET_MS[tier]);
});
