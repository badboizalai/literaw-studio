// SPEC-U04 E2E: Before/After peek (hold `\`) and pixel-exact split view (`Y`, `Shift+Y`, divider).
import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { type CanvasSnapshot, openDevelopCanvas, pixelAt, readWebGlCanvas, setupCanvasHarness, waitFrames } from "../fixtures/canvas/harness";
import { makeComparePattern } from "../fixtures/canvas/patterns";

const vi = JSON.parse(readFileSync(new URL("../../../locales/vi.json", import.meta.url), "utf8"));

// TC-E2E-022
test("holding Backslash shows prepared Before frame with 0 param writes and releases cleanly", async ({ page }) => {
  const w = 128;
  const h = 96;
  const afterPx = makeComparePattern(w, h, "after");
  const beforePx = makeComparePattern(w, h, "before");

  await setupCanvasHarness(page, { imageW: w, imageH: h, autoBefore: { w, h, rgba: beforePx } });
  await openDevelopCanvas(page, { w, h, rgba: afterPx });

  await page.keyboard.press("Control+Digit1");

  // Wait for 500 ms idle prepare (REQ-U04-13).
  await expect
    .poll(() => page.evaluate(() => window.canvasMock.compareCalls.includes("prepare")), {
      timeout: 3000,
    })
    .toBe(true);

  const afterSnap = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
  const cx = afterSnap.width >> 1;
  const cy = afterSnap.height >> 1;
  const [ar, , ab] = pixelAt(afterSnap, cx, cy);
  expect(ar).toBeGreaterThan(180);
  expect(ab).toBeLessThan(90);

  // Hold `\` -> shows "Gốc" label and Before pixels without touching dev_set_params.
  await page.keyboard.down("Backslash");
  await expect(page.locator("#module-edit .compare-label.first")).toHaveText(vi.common.compare.label.before);
  const peekSnap = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
  const [br, , bb] = pixelAt(peekSnap, cx, cy);
  expect(bb).toBeGreaterThan(170);
  expect(br).toBeLessThan(90);
  expect(await page.evaluate(() => window.canvasMock.setParamsCalls.length)).toBe(0);

  // Release `\` -> returns to After pixels and hides label.
  await page.keyboard.up("Backslash");
  await expect(page.locator("#module-edit .compare-label.first")).toHaveCount(0);
  const releasedSnap = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
  expect(pixelAt(releasedSnap, cx, cy)).toEqual(pixelAt(afterSnap, cx, cy));

  expect(await page.evaluate(() => window.canvasMock.setParamsCalls)).toEqual([]);

  // After a non-geometry slider edit, Before frame remains valid when holding `\`.
  const exposure = page.locator('[data-panel="edit.basic"] [role="slider"][data-help-key="edit.basic.exposure"]');
  await expect(exposure).toBeVisible();
  const track = (await exposure.boundingBox())!;
  await page.mouse.click(track.x + track.width * 0.7, track.y + track.height / 2);
  await expect.poll(() => page.evaluate(() => window.canvasMock.setParamsCalls.length)).toBe(1);
  await page.keyboard.down("Backslash");
  await expect(page.locator("#module-edit .compare-label.first")).toHaveText(vi.common.compare.label.before);
  const peekAgain = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
  expect(pixelAt(peekAgain, cx, cy)).toEqual(pixelAt(peekSnap, cx, cy));
  await page.keyboard.up("Backslash");
  expect(await page.evaluate(() => window.canvasMock.setParamsCalls.length)).toBe(1);
});

// TC-E2E-VIEW-003
test("split view aligns Before/After pixel-for-pixel, moves divider without core renders, and flips with Shift+Y", async ({
  page,
}) => {
  const w = 128;
  const h = 96;
  const afterPx = makeComparePattern(w, h, "after");
  const beforePx = makeComparePattern(w, h, "before");

  await setupCanvasHarness(page, { imageW: w, imageH: h, autoBefore: { w, h, rgba: beforePx } });
  const canvas = await openDevelopCanvas(page, { w, h, rgba: afterPx });

  await page.keyboard.press("Control+Digit1");
  await expect(canvas).toHaveAttribute("aria-label", /100/);

  // Capture full-screen reference snapshots for After and Before at 100 %.
  const fullAfter = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
  await page.keyboard.down("Backslash");
  await expect(page.locator("#module-edit .compare-label.first")).toBeVisible();
  const fullBefore = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
  await page.keyboard.up("Backslash");
  await waitFrames(page, 2);

  // Enter vertical split mode at 50 %.
  await page.keyboard.press("KeyY");
  const divider = page.locator('#module-edit [role="separator"]');
  await expect(divider).toBeVisible();
  await expect(divider).toHaveAttribute("aria-orientation", "vertical");
  await expect(divider).toHaveAttribute("aria-valuenow", "50");

  const assertSplit = (split: CanvasSnapshot, vertical: boolean, fraction = 0.5) => {
    const edge = Math.round(fraction * (vertical ? split.width : split.height));
    let mismatches = 0;
    for (let y = 0; y < split.height; y++) {
      for (let x = 0; x < split.width; x++) {
        const reference = (vertical ? x : y) < edge ? fullBefore : fullAfter;
        const offset = (y * split.width + x) * 4;
        if (split.data.subarray(offset, offset + 4).some((value, channel) => value !== reference.data[offset + channel])) {
          mismatches++;
        }
      }
    }
    expect(mismatches).toBe(0);
  };
  expect(pixelAt(fullBefore, fullBefore.width >> 1, fullBefore.height >> 1))
    .not.toEqual(pixelAt(fullAfter, fullAfter.width >> 1, fullAfter.height >> 1));
  assertSplit(await readWebGlCanvas(page, '#module-edit canvas[role="img"]'), true);

  const coreCalls = () => page.evaluate(() => ({
    params: window.canvasMock.setParamsCalls.length,
    viewport: window.canvasMock.viewportCalls.length,
    compare: window.canvasMock.compareCalls.length,
  }));
  const beforeCounts = await coreCalls();

  await divider.focus();
  await page.keyboard.press("ArrowRight");
  await expect(divider).toHaveAttribute("aria-valuenow", "51");
  await page.keyboard.press("Shift+ArrowRight");
  await expect(divider).toHaveAttribute("aria-valuenow", "61");

  const box = (await divider.boundingBox())!;
  const canvasBox = (await canvas.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(canvasBox.x + canvasBox.width * 0.5, box.y + box.height / 2, { steps: 8 });
  await page.mouse.up();
  await expect(divider).toHaveAttribute("aria-valuenow", "50");
  await waitFrames(page);
  expect(await coreCalls()).toEqual(beforeCounts);

  await page.keyboard.press("Shift+KeyY");
  await expect(divider).toHaveAttribute("aria-orientation", "horizontal");
  const fraction = await divider.evaluate((bar) => parseFloat(bar.style.getPropertyValue("--pos")) / 100);
  assertSplit(await readWebGlCanvas(page, '#module-edit canvas[role="img"]'), false, fraction);
});
