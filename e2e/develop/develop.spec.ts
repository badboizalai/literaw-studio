// SPEC-U03 T-U03-15: Develop E2E flows (TC-E2E-DEVUI-001..006).
// Runs on the Vite web build with a stateful Tauri IPC stand-in.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { openDevelopSession } from "../../tools/bench/slider_latency/developFixture";

const vi = JSON.parse(readFileSync(resolve(__dirname, "../../locales/vi.json"), "utf8"));

// TC-E2E-DEVUI-001 (AC-U03-10, REQ-U03-13)
test("TC-E2E-DEVUI-001 reset Basic section preserves HSL and Reset All confirms then undoes", async ({ page }) => {
  await openDevelopSession(page, {
    exposure: { ev: 1.2 },
    tone: { highlights: -20, shadows: 15, whites: 10 },
    hsl: { red: { h: 12, s: 18 } },
  });

  await page.locator('[data-panel="edit.basic"] button[data-help-key="edit.panel.reset"]').click();
  await expect
    .poll(() => page.evaluate(() => window.devE2E.setCalls.at(-1)))
    .toMatchObject({
      patch: { wb: null, exposure: null, tone: null, presence: null },
      label: "reset",
    });
  const afterSection = await page.evaluate(() => window.devE2E.params);
  expect(afterSection).toMatchObject({ hsl: { red: { h: 12, s: 18 } } });

  // Reset All -> Cancel leaves params unchanged.
  await page.locator('[data-panel="edit.basic"] button[data-help-key="edit.panel.reset_all"]').click();
  const dialog = page.getByRole("alertdialog").or(page.getByRole("dialog"));
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: vi.common.button.cancel }).click();
  expect(await page.evaluate(() => window.devE2E.resetCalls)).toHaveLength(0);

  // Reset All -> Confirm calls scope:'all', then Ctrl+Z restores.
  await page.locator('[data-panel="edit.basic"] button[data-help-key="edit.panel.reset_all"]').click();
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: vi.edit.panel.reset_all.label }).click();
  await expect.poll(() => page.evaluate(() => window.devE2E.resetCalls)).toEqual([{ scope: "all" }]);
  expect(await page.evaluate(() => window.devE2E.params)).toEqual({});

  await page.keyboard.press("Control+z");
  await expect.poll(() => page.evaluate(() => window.devE2E.params)).toEqual(afterSection);
});

// TC-E2E-DEVUI-002 (AC-U03-12, REQ-U03-16, REQ-U03-17)
test("TC-E2E-DEVUI-002 histogram hover/drag and pixel readout", async ({ page }) => {
  await openDevelopSession(page);
  const histogram = page.locator('[data-help-key="view.histogram.main"]');
  test.fixme((await histogram.count()) === 0, "Histogram is not mounted in AppShell until dev_get_histogram lands in core");
  const box = (await histogram.boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.22, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.22 + 40, box.y + box.height / 2);
  await page.mouse.up();
  await expect.poll(() => page.evaluate(() => window.devE2E.setCalls.some((c) => "tone" in c.patch))).toBe(true);
});

// TC-E2E-DEVUI-003 (AC-U03-14, AC-U03-15, REQ-U03-20, REQ-U03-22)
test("TC-E2E-DEVUI-003 curve editor and color wheel keyboard + ARIA in vi and en", async ({ page }) => {
  await openDevelopSession(page, {
    curve: {
      rgb: [
        [0, 0],
        [64 / 255, 64 / 255],
        [192 / 255, 192 / 255],
        [1, 1],
      ],
    },
  });

  const points = page.locator('[data-panel="edit.curve"] [data-graph] [data-point]');
  await expect(points).toHaveCount(4);
  await points.nth(1).focus();
  await expect(points.nth(1)).toHaveAttribute("aria-valuetext", /64.*64/);
  for (let i = 0; i < 5; i++) await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Shift+ArrowRight");
  await expect(points.nth(1)).toHaveAttribute("aria-valuetext", /74.*69/);

  await points.nth(2).focus();
  await page.keyboard.press("Delete");
  await expect(points).toHaveCount(3);
  await points.first().focus();
  await page.keyboard.press("Delete");
  await expect(points).toHaveCount(3); // endpoints cannot be deleted

  // Switch to English and check localized valuetext + ColorWheel 3 labeled sliders.
  await page.getByRole("button", { name: /English/i }).click();
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await expect(points.nth(1)).toHaveAttribute("aria-valuetext", /in 74, out 69/i);

  const wheelGroup = page.locator('[data-panel="edit.grading"] [role="group"]').first();
  await expect(wheelGroup.getByRole("slider")).toHaveCount(3);
  const wheelSlider = wheelGroup.locator('[data-wheel] [role="slider"]').first();
  await wheelSlider.focus();
  for (let i = 0; i < 5; i++) await page.keyboard.press("ArrowRight");
  for (let i = 0; i < 3; i++) await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Alt+ArrowUp");
  await expect.poll(() => page.evaluate(() => window.devE2E.setCalls.some((c) => "grading" in c.patch))).toBe(true);
});

// TC-E2E-DEVUI-004 (AC-U03-16, REQ-U03-23, REQ-U03-24)
test("TC-E2E-DEVUI-004 WB eyedropper (pick, clipped toast, Esc) and HSL TAT drag", async ({ page }) => {
  await openDevelopSession(page);
  const overlay = page.locator("#module-edit canvas.tools");
  await expect(overlay).toBeVisible();
  const box = (await overlay.boundingBox())!;

  await page.locator('button[data-help-key="edit.wb.picker"]').click();
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect.poll(() => page.evaluate(() => window.devE2E.wbPicks.length)).toBe(1);

  // Clipped area (x < 40 in mock) shows out-of-range toast and does not add a WB patch.
  const callsBefore = await page.evaluate(() => window.devE2E.setCalls.length);
  await page.locator('button[data-help-key="edit.wb.picker"]').click();
  await page.mouse.click(box.x + 2, box.y + box.height / 2);
  await expect(page.getByRole("status").or(page.getByRole("alert"))).toContainText(
    vi.edit.wb.picker_out_of_range.tooltip_short,
  );
  expect(await page.evaluate(() => window.devE2E.setCalls.length)).toBe(callsBefore);
  await page.keyboard.press("Escape");

  // TAT HSL vertical drag emits dev_color_sample + hsl_tat_patch.
  await page.locator('button[data-help-key="edit.hsl.tat"]').click();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2 - 20);
  await page.mouse.up();
  await expect.poll(() => page.evaluate(() => window.devE2E.tatSteps.length)).toBeGreaterThan(0);
});

// TC-E2E-DEVUI-005 (AC-U03-17, REQ-U03-25, REQ-U03-26)
test("TC-E2E-DEVUI-005 Auto tone 1 History step + undo, and LUT valid/invalid import", async ({ page }) => {
  await openDevelopSession(page);
  await page.locator('[data-panel="edit.basic"] button[data-help-key="edit.basic.auto"]').click();
  await expect.poll(() => page.evaluate(() => window.devE2E.autoCalls)).toBe(1);
  await expect
    .poll(() => page.evaluate(() => window.devE2E.setCalls.at(-1)))
    .toMatchObject({ label: "auto", patch: { exposure: { ev: 0.65 } } });

  await page.keyboard.press("Control+z");
  await expect.poll(() => page.evaluate(() => window.devE2E.undoCount)).toBe(1);

  const fileInput = page.locator('[data-panel="edit.profile"] input[type="file"]');
  await fileInput.setInputFiles({
    name: "film.cube",
    mimeType: "text/plain",
    buffer: Buffer.from("LUT_3D_SIZE 2\n0 0 0\n"),
  });
  await expect.poll(() => page.evaluate(() => window.devE2E.params)).toMatchObject({ look: { lut_id: "lut_film" } });

  await fileInput.setInputFiles({
    name: "broken.cube",
    mimeType: "text/plain",
    buffer: Buffer.from("invalid"),
  });
  await expect(page.locator('[data-panel="edit.profile"]')).toContainText(vi.common.error.lut_invalid);
  expect(await page.evaluate(() => window.devE2E.params)).toMatchObject({ look: { lut_id: "lut_film" } });
});

// TC-E2E-DEVUI-006 (AC-U03-18, REQ-U03-27)
test("TC-E2E-DEVUI-006 crop keeps a 4:5 ratio and straightens a 3.2° line", async ({ page }) => {
  await openDevelopSession(page, {
    geometry: { crop: { x: 0.2, y: 0.2, w: 0.36, h: 0.6, aspect: "4:5" } },
  });
  const cropPanel = page.locator('[data-panel="edit.crop"]');
  await expect(cropPanel.locator('select[data-help-key="edit.crop.aspect"]')).toHaveValue("4:5");
  await page.keyboard.press("Shift+C");
  const cropButton = cropPanel.locator('button[data-help-key="edit.crop.tool"]');
  await expect(cropButton).toHaveAttribute("aria-pressed", "true");
  const overlay = page.locator("#module-edit canvas.tools");
  const box = (await overlay.boundingBox())!;
  const scale = Math.min(box.width / 640, box.height / 480);
  const cornerX = box.x + box.width / 2 + (0.56 - 0.5) * 640 * scale;
  const cornerY = box.y + box.height / 2 + (0.8 - 0.5) * 480 * scale;
  await page.mouse.move(cornerX, cornerY);
  await page.mouse.down();
  await page.mouse.move(cornerX + 30, cornerY + 30);
  expect(await page.evaluate(() => window.devE2E.setCalls)).toHaveLength(0);
  await page.mouse.up();
  await expect.poll(() => page.evaluate(() => window.devE2E.setCalls.length)).toBe(1);
  const crop = await page.evaluate(() => (window.devE2E.params.geometry as { crop: { w: number; h: number } }).crop);
  expect(crop.w).toBeGreaterThan(0.36);
  expect(Math.abs(crop.w * 640 - crop.h * 480 * 0.8)).toBeLessThanOrEqual(1);

  await cropPanel.locator('button[data-help-key="edit.crop.straighten_tool"]').click();
  const x = box.x + box.width / 2 - 100;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 200, y - 200 * Math.tan(3.2 * Math.PI / 180));
  await page.mouse.up();
  await expect.poll(() => page.evaluate(() => {
    const { crop } = window.devE2E.params.geometry as { crop: { angle: number } };
    return Math.abs(crop.angle + 3.2);
  })).toBeLessThanOrEqual(0.1);
});
