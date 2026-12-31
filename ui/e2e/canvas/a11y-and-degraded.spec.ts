// SPEC-U04 E2E: GPU lost degraded state, axe-core a11y (vi/en), keyboard navigation, and text/IME shortcut guard.
import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import {
  injectAxe,
  openDevelopCanvas,
  pixelAt,
  readWebGlCanvas,
  setupCanvasHarness,
} from "../fixtures/canvas/harness";
import { makeComparePattern } from "../fixtures/canvas/patterns";

const locales = {
  vi: JSON.parse(readFileSync(new URL("../../../locales/vi.json", import.meta.url), "utf8")),
  en: JSON.parse(readFileSync(new URL("../../../locales/en.json", import.meta.url), "utf8")),
};
const vi = locales.vi;

// TC-E2E-012
test("dev://degraded gpu_lost keeps last frame visible, shows aria-live loading, and clears on next frame", async ({
  page,
}) => {
  const w = 128;
  const h = 96;
  const firstFrame = makeComparePattern(w, h, "after");
  const recoveredFrame = makeComparePattern(w, h, "before");

  await setupCanvasHarness(page, { imageW: w, imageH: h });
  await openDevelopCanvas(page, { w, h, rgba: firstFrame });

  const beforeLost = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
  const cx = beforeLost.width >> 1;
  const cy = beforeLost.height >> 1;
  const [r0, g0, b0] = pixelAt(beforeLost, cx, cy);
  expect(r0 + g0 + b0).toBeGreaterThan(0);

  // Emit gpu_lost -> loading indicator appears, last frame stays on canvas (no black frame).
  await page.evaluate(() => window.canvasMock.loseGpu());
  const status = page.locator('#module-edit .status[aria-live="polite"]');
  await expect(status).toContainText(vi.common.canvas.loading);

  const duringLost = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
  expect(pixelAt(duringLost, cx, cy)).toEqual(pixelAt(beforeLost, cx, cy));

  // New frame arrives -> loading indicator clears and new pixels appear.
  await page.evaluate(
    (rgba) => window.canvasMock.sendFrame({ w: 128, h: 96, rgba }),
    recoveredFrame,
  );
  await expect(status).not.toContainText(vi.common.canvas.loading);
  const afterRecovery = await readWebGlCanvas(page, '#module-edit canvas[role="img"]');
  expect(pixelAt(afterRecovery, cx, cy)).not.toEqual(pixelAt(beforeLost, cx, cy));
});

// TC-E2E-021
test("Develop canvas and split divider pass axe-core (0 serious/critical) with localized ARIA in vi and en", async ({
  page,
}) => {
  const w = 128;
  const h = 96;
  const afterPx = makeComparePattern(w, h, "after");
  const beforePx = makeComparePattern(w, h, "before");

  await setupCanvasHarness(page, { imageW: w, imageH: h, autoBefore: { w, h, rgba: beforePx } });
  const canvas = await openDevelopCanvas(page, { w, h, rgba: afterPx });
  await injectAxe(page);

  await page.keyboard.press("Control+Digit1");
  await page.keyboard.press("KeyY");
  const divider = page.locator('#module-edit [role="separator"]');
  await expect(divider).toBeVisible();

  for (const locale of ["vi", "en"] as const) {
    if (locale === "en") {
      await page.locator('[data-locale="en"]').click();
      await expect(page.locator("html")).toHaveAttribute("lang", "en");
    }

    const canvasLabel = locale === "vi" ? "Ảnh đang chỉnh, 100 %, chia đôi trước/sau" : "Photo being edited, 100%, before/after split";
    await expect(canvas).toHaveAccessibleName(canvasLabel);
    await expect(divider).toHaveAccessibleName(locales[locale].view.compare.divider.label);
    await expect(divider).toHaveAttribute("aria-valuenow", "50");
    await divider.focus();
    await expect(divider).toBeFocused();

    const violations = await page.evaluate(async () => {
      const { violations } = await window.axe!.run();
      return violations
        .filter(({ impact }) => impact === "serious" || impact === "critical")
        .map(({ id, nodes }) => ({ id, targets: nodes.map(({ target }) => target) }));
    });
    expect(violations, `axe serious/critical violations (${locale})`).toEqual([]);
  }
});

// TC-E2E-013
test("keyboard shortcuts work on canvas and are ignored inside text inputs and during IME composition", async ({
  page,
}) => {
  const w = 64;
  const h = 48;
  // Include clipped white (255, 255, 255) pixels so `J` clipping overlay visibly renders.
  const clipped = new Array<number>(w * h * 4).fill(255);
  const beforePx = makeComparePattern(w, h, "before");

  await setupCanvasHarness(page, { imageW: w, imageH: h, autoBefore: { w, h, rgba: beforePx } });
  const canvas = await openDevelopCanvas(page, { w, h, rgba: clipped });

  const clippingVisible = async () => {
    const snap = await readWebGlCanvas(page, "#module-edit canvas.clip");
    return pixelAt(snap, snap.width >> 1, snap.height >> 1)[3] > 0;
  };

  // Establish that J works in Develop and turn clipping back off before testing guards.
  await page.keyboard.press("KeyJ");
  expect(await clippingVisible()).toBe(true);
  await page.keyboard.press("KeyJ");
  expect(await clippingVisible()).toBe(false);

  const label = await canvas.getAttribute("aria-label");
  const assertUnchanged = async () => {
    await expect(page.locator('#module-edit [role="separator"]')).toHaveCount(0);
    await expect(page.locator("#module-edit .compare-label.first")).toHaveCount(0);
    expect(await canvas.getAttribute("aria-label")).toBe(label);
    expect(await clippingVisible()).toBe(false);
    expect(await page.evaluate(() => window.canvasMock.compareCalls.filter((mode) => mode === "show"))).toEqual([]);
  };

  const basic = page.locator('[data-panel="edit.basic"]');
  await basic.locator("button.value").first().click();
  const input = basic.locator('input[inputmode="decimal"]');
  await expect(input).toBeFocused();
  await page.keyboard.down("Backslash");
  for (const key of ["KeyZ", "KeyJ", "KeyY"]) await page.keyboard.press(key);
  await assertUnchanged();
  await page.keyboard.up("Backslash");
  await input.press("Escape");
  await expect(input).toHaveCount(0);

  // Dispatch composing keydowns from the focused control outside the numeric input.
  await page.evaluate(() => {
    const target = document.activeElement!;
    for (const code of ["Backslash", "KeyZ", "KeyJ", "KeyY"]) {
      target.dispatchEvent(new KeyboardEvent("keydown", { code, bubbles: true, cancelable: true, isComposing: true }));
    }
  });
  await assertUnchanged();
});
