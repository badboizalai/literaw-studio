// TC-E2E-LIB-005 (SPEC-U02 AC-U02-15) on the web build with a stand-in core.
import { expect, test } from "@playwright/test";
import { calls, openApp, openFolder } from "../../../tools/bench/library_soak/core";

test("TC-E2E-LIB-005 compares 3 images with synced zoom and pan", async ({ page }) => {
  await openApp(page, [{ path: "/photos", count: 5 }]);
  await openFolder(page);
  await page.keyboard.press("Home");
  await page.keyboard.press("Shift+ArrowRight");
  await page.keyboard.press("Shift+ArrowRight");
  await page.keyboard.press("c");

  const panes = page.locator("[data-compare] [data-pane]");
  await expect(panes).toHaveCount(3);
  await expect.poll(() => panes.locator("img").first().evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(2560);
  await page.keyboard.press("z");
  await page.keyboard.press("Shift+ArrowRight");
  await page.keyboard.press("Shift+ArrowDown");

  // Offset of each image's centre from its pane's centre, in CSS px.
  const offsets = await panes.evaluateAll((all) =>
    all.map((pane) => {
      const p = pane.getBoundingClientRect();
      const i = pane.querySelector("img")!.getBoundingClientRect();
      return { x: i.x + i.width / 2 - p.x - p.width / 2, y: i.y + i.height / 2 - p.y - p.height / 2, width: i.width / p.width };
    }),
  );
  expect(offsets[0].width).toBeGreaterThan(1);
  expect(offsets[0].x).toBeLessThan(0);
  for (const other of offsets.slice(1)) {
    expect(Math.abs(other.x - offsets[0].x)).toBeLessThanOrEqual(1);
    expect(Math.abs(other.y - offsets[0].y)).toBeLessThanOrEqual(1);
  }

  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("p");
  await expect.poll(async () => (await calls(page)).at(-1)).toMatchObject({
    cmd: "lib_set_flag",
    args: { imageIds: ["f0i1"], flag: "pick" },
  });
  await page.keyboard.press("Escape");
  await expect(page.getByRole("grid")).toBeFocused();
});
