// SPEC-U04 E2E: 100 % / 200 % pixel-exact rendering at DPR 1.5 and zoom shortcuts (Z, Ctrl+0/1/+/−).
import { expect, test } from "@playwright/test";
import { openDevelopCanvas, pixelAt, readWebGlCanvas, setupCanvasHarness } from "../fixtures/canvas/harness";
import { makeCheckerboard, makeTargetImage } from "../fixtures/canvas/patterns";

// Chromium uses the actual device scale for ResizeObserver device-pixel sizes.
test.use({
  deviceScaleFactor: 1.5,
  launchOptions: { args: ["--enable-unsafe-swiftshader", "--force-device-scale-factor=1.5"] },
});

// TC-E2E-VIEW-001
test("100 % and 200 % zoom render 1:1 and 2:2 device pixels at DPR 1.5 with no interpolation", async ({ page }) => {
  const w = 128;
  const h = 96;
  const checker = makeCheckerboard(w, h);
  await setupCanvasHarness(page, { imageW: w, imageH: h });
  const canvas = await openDevelopCanvas(page, { w, h, rgba: checker });

  for (const [scale, key] of [[1, "Control+Digit1"], [2, "Control+Equal"]] as const) {
    await page.keyboard.press(key);
    await expect(canvas).toHaveAttribute("aria-label", new RegExp(`${100 * scale} %`));
    const snap = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
    expect(snap.dpr).toBe(1.5);
    expect(Math.abs(snap.width - Math.round(snap.cssW * snap.dpr))).toBeLessThanOrEqual(1);
    expect(Math.abs(snap.height - Math.round(snap.cssH * snap.dpr))).toBeLessThanOrEqual(1);

    const originX = Math.round((snap.width - w * scale) / 2);
    const originY = Math.round((snap.height - h * scale) / 2);
    let mismatches = 0;
    for (let y = 0; y < h * scale; y++) {
      for (let x = 0; x < w * scale; x++) {
        const value = checker[(Math.floor(y / scale) * w + Math.floor(x / scale)) * 4];
        const [r, g, b, a] = pixelAt(snap, originX + x, originY + y);
        if (r !== value || g !== value || b !== value || a !== 255) mismatches++;
      }
    }
    expect(mismatches, `checkerboard at ${100 * scale}%`).toBe(0);
  }
});

// TC-E2E-VIEW-002
test("Z toggles Fit <-> 100 % anchored at cursor, Ctrl+1/0 and Ctrl++ step zoom levels", async ({ page }) => {
  // L2 frame 400x300 -> L0 image dimensions 1600x1200 so Fit < 100 %.
  const fw = 400;
  const fh = 300;
  const targetX = 280;
  const targetY = 120;
  const img = makeTargetImage(fw, fh, targetX, targetY, 8, 8, "rect");

  await setupCanvasHarness(page, { imageW: fw * 4, imageH: fh * 4 });
  const canvas = await openDevelopCanvas(page, { w: fw, h: fh, rgba: img, level: 2 });

  const box = (await canvas.boundingBox())!;
  const fitScale = Math.min(box.width / (fw * 4), box.height / (fh * 4));
  const fitTx = (box.width - fw * 4 * fitScale) / 2;
  const fitTy = (box.height - fh * 4 * fitScale) / 2;
  const cursorRelX = fitTx + targetX * 4 * fitScale;
  const cursorRelY = fitTy + targetY * 4 * fitScale;

  const targetCenter = async () => {
    const snap = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
    let minX = snap.width, minY = snap.height, maxX = -1, maxY = -1;
    for (let y = 0; y < snap.height; y++) {
      for (let x = 0; x < snap.width; x++) {
        const [r, g, b] = pixelAt(snap, x, y);
        if (g > 130 && r < 60 && b < 80) {
          minX = Math.min(minX, x);
          maxX = Math.max(maxX, x);
          minY = Math.min(minY, y);
          maxY = Math.max(maxY, y);
        }
      }
    }
    expect(maxX).toBeGreaterThan(minX);
    expect(maxY).toBeGreaterThan(minY);
    return [(minX + maxX + 1) / (2 * snap.dpr), (minY + maxY + 1) / (2 * snap.dpr)];
  };

  const [fitX, fitY] = await targetCenter();
  expect(Math.abs(fitX - cursorRelX)).toBeLessThanOrEqual(1);
  expect(Math.abs(fitY - cursorRelY)).toBeLessThanOrEqual(1);
  await page.mouse.move(box.x + cursorRelX, box.y + cursorRelY);
  await page.keyboard.press("KeyZ");
  await expect(canvas).toHaveAttribute("aria-label", /100 %/);
  const [actualX, actualY] = await targetCenter();
  expect(Math.abs(actualX - fitX)).toBeLessThanOrEqual(1);
  expect(Math.abs(actualY - fitY)).toBeLessThanOrEqual(1);

  // Z again -> back to Fit.
  await page.keyboard.press("KeyZ");
  await expect(canvas).not.toHaveAttribute("aria-label", /100/);

  // Ctrl+1 -> 100 %, Ctrl++ x3 -> 200 %, 300 %, 400 %, Ctrl+0 -> Fit.
  await page.keyboard.press("Control+Digit1");
  await expect(canvas).toHaveAttribute("aria-label", /100/);
  await page.keyboard.press("Control+Equal");
  await expect(canvas).toHaveAttribute("aria-label", /200/);
  await page.keyboard.press("Control+Equal");
  await expect(canvas).toHaveAttribute("aria-label", /300/);
  await page.keyboard.press("Control+Equal");
  await expect(canvas).toHaveAttribute("aria-label", /400/);
  await page.keyboard.press("Control+Digit0");
  await expect(canvas).not.toHaveAttribute("aria-label", /400/);
});
