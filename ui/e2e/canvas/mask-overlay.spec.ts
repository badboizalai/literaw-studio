// SPEC-U04 E2E: Mask overlay alignment (<= 1 px CSS across 37 %/100 %/200 % + pan), red/bw modes, and live refresh.
import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import {
  type CanvasSnapshot,
  openDevelopCanvas,
  pixelAt,
  readWebGlCanvas,
  setupCanvasHarness,
  waitFrames,
} from "../fixtures/canvas/harness";
import { makeTargetImage } from "../fixtures/canvas/patterns";

/** Finds the leftmost and rightmost x where `predicate` holds along row `y`. */
function findHorizontalSpan(
  snap: CanvasSnapshot,
  y: number,
  predicate: (px: [number, number, number, number]) => boolean,
): [number, number] | null {
  let left = -1;
  let right = -1;
  for (let x = 0; x < snap.width; x++) {
    if (predicate(pixelAt(snap, x, y))) {
      if (left === -1) left = x;
      right = x;
    }
  }
  return left === -1 ? null : [left, right];
}

// TC-E2E-VIEW-004
// TC-E2E-011
test("radial mask overlay aligns within 1 px CSS across zooms/pan, matches red/bw alpha, and refreshes on version bump", async ({
  page,
}) => {
  // L2 frame 518x300 -> L0 image 2072x1200 so Fit is ~37 %.
  const fw = 518;
  const fh = 300;
  const cx = fw / 2;
  const cy = 150;
  const rxV1 = 30;
  const ryV1 = 24;
  const plateauV1 = 200; // alpha = 200 / 255

  const img = makeTargetImage(fw, fh, cx, cy, rxV1, ryV1, "ellipse");
  // Grayscale PNGs use the same center as the image. V1 matches its ellipse at alpha 200.
  // V2 expands the radii to (48, 36) and raises the alpha to 255.
  const masks = [1, 2].map((v) => readFileSync(new URL(`../fixtures/canvas/mask-v${v}.png`, import.meta.url)));

  await page.route(/\/mask\/first\/m1\.png/, (route) => {
    const url = route.request().url();
    return route.fulfill({
      status: 200,
      contentType: "image/png",
      headers: { "Access-Control-Allow-Origin": "*" },
      body: masks[url.includes("v=2") ? 1 : 0],
    });
  });

  await setupCanvasHarness(page, { imageW: fw * 4, imageH: fh * 4 });
  const canvas = await openDevelopCanvas(page, { w: fw, h: fh, rgba: img, level: 2 });

  // Activate red mask overlay via test-mode hook on ImageCanvas (until M01 T-M01-12 mounts MaskPanel).
  await page.evaluate(() => window.__literawMaskOverlay!({ maskId: "m1", mode: "red" }));

  const isGreenTarget = ([r, g]: [number, number, number, number]) => g > 130 && r < 60;
  const isRedMask = ([r, g]: [number, number, number, number]) => r > 50 && r > g * 2;

  const assertAligned = async (label: string) => {
    await expect
      .poll(async () => {
        const m = await readWebGlCanvas(page, "#module-edit canvas.mask");
        return findHorizontalSpan(m, m.height >> 1, isRedMask) !== null;
      })
      .toBe(true);

    const imgSnap = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
    const maskSnap = await readWebGlCanvas(page, "#module-edit canvas.mask");
    const row = imgSnap.height >> 1;
    const imgSpan = findHorizontalSpan(imgSnap, row, isGreenTarget);
    const maskSpan = findHorizontalSpan(maskSnap, row, isRedMask);
    expect(imgSpan, `${label} image span`).not.toBeNull();
    expect(maskSpan, `${label} mask span`).not.toBeNull();
    const maxDevPx = imgSnap.dpr; // <= 1 px CSS
    expect(Math.abs(maskSpan![0] - imgSpan![0]), `${label} left edge`).toBeLessThanOrEqual(maxDevPx);
    expect(Math.abs(maskSpan![1] - imgSpan![1]), `${label} right edge`).toBeLessThanOrEqual(maxDevPx);
    return { imgSnap, maskSnap, maskSpan: maskSpan! };
  };

  // 1. Fit (~37 %)
  await expect(canvas).toHaveAttribute("aria-label", /37 %/);
  const fitResult = await assertAligned("fit (~37%)");
  // Verify red mode opacity: mask.glsl outputs vec4(u_mask_color, 0.5 * alpha) with SRC_ALPHA blend -> R = round(255 * 0.5 * alpha).
  const expectedRed = Math.round(255 * 0.5 * (plateauV1 / 255));
  const [redCenterR] = pixelAt(
    fitResult.maskSnap,
    (fitResult.maskSpan[0] + fitResult.maskSpan[1]) >> 1,
    fitResult.maskSnap.height >> 1,
  );
  expect(Math.abs(redCenterR - expectedRed)).toBeLessThanOrEqual(1);

  // 2. 100 %
  await page.keyboard.press("Control+Digit1");
  await expect(canvas).toHaveAttribute("aria-label", /100/);
  await assertAligned("100%");

  // 3. 200 % + pan
  await page.keyboard.press("Control+Equal");
  await expect(canvas).toHaveAttribute("aria-label", /200/);
  const zoomed = await assertAligned("200%");
  const surface = page.locator("#module-edit .surface");
  const box = (await surface.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 40, box.y + box.height / 2);
  await page.mouse.up();
  await waitFrames(page, 2);
  const panned = await assertAligned("200% panned");
  expect(panned.maskSpan[0] - zoomed.maskSpan[0]).toBeGreaterThan(0);

  // 4. Switch to bw mode -> gray = round(255 * alpha) +/- 1.
  await page.keyboard.press("Control+Digit0");
  await page.evaluate(() => window.__literawMaskOverlay!({ maskId: "m1", mode: "bw" }));
  await waitFrames(page, 3);
  const bwSnap = await readWebGlCanvas(page, "#module-edit canvas.mask");
  const [bwR, bwG, bwB] = pixelAt(bwSnap, bwSnap.width >> 1, bwSnap.height >> 1);
  expect(Math.abs(bwR - plateauV1)).toBeLessThanOrEqual(1);
  expect(bwG).toBe(bwR);
  expect(bwB).toBe(bwR);

  // 5. Bump paramsVersion via dev://mask-state -> overlay reloads v2 mask (alpha = 255, wider span).
  await page.evaluate(() => window.canvasMock.updateMask(2));
  await expect
    .poll(async () => {
      const s = await readWebGlCanvas(page, "#module-edit canvas.mask");
      return pixelAt(s, s.width >> 1, s.height >> 1)[0];
    })
    .toBe(255);
});
