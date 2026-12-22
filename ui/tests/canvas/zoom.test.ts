import { describe, expect, it } from "vitest";
import { cssToImage, imageToCss, zoomPercent, type ViewTransform } from "../../src/lib/canvas/transform";
import {
  fitView,
  isFit,
  panBy,
  panByKey,
  toggleFitActual,
  zoomAt,
  zoomPreset,
  zoomStep,
} from "../../src/lib/canvas/zoom";

const size = { imageW: 6000, imageH: 4000, canvasCssW: 1000, canvasCssH: 800, dpr: 1.5 };
const fit = fitView(size);
const pct = (t: ViewTransform) => Math.round(zoomPercent(t) * 100) / 100;

describe("zoom", () => {
  it("fit contains and centres the image; fill covers the canvas", () => {
    expect(isFit(fit)).toBe(true);
    expect(fit.scale * 6000).toBeCloseTo(1000, 9);
    expect(fit.tx).toBeCloseTo(0, 9);
    expect(fit.ty).toBeCloseTo((800 - 4000 * fit.scale) / 2, 9);
    const fill = zoomPreset(fit, "fill");
    expect(fill.scale * 4000).toBeCloseTo(800, 9);
    expect(fill.tx).toBeCloseTo((1000 - 6000 * fill.scale) / 2, 9);
  });

  // TC-UNIT-VIEW-002
  it("actual and double are device-pixel ratios", () => {
    expect(zoomPreset(fit, "actual").scale).toBeCloseTo(1 / 1.5, 12);
    expect(zoomPreset(fit, "double").scale).toBeCloseTo(2 / 1.5, 12);
  });

  // TC-UNIT-VIEW-003
  it("Z toggles Fit ↔ 100 % keeping the point under the cursor", () => {
    const p = cssToImage(fit, 250, 300);
    const z = toggleFitActual(fit, [250, 300]);
    expect(pct(z)).toBe(100);
    const [x, y] = imageToCss(z, ...p);
    expect(Math.abs(x - 250)).toBeLessThanOrEqual(1);
    expect(Math.abs(y - 300)).toBeLessThanOrEqual(1);
    expect(toggleFitActual(z, [250, 300])).toEqual(fit);
  });

  // TC-UNIT-VIEW-003
  it("steps 100 % → 200 → 300 → 400 and back through the table", () => {
    let t = zoomPreset(fit, "actual");
    const seen = [1, 2, 3].map(() => pct((t = zoomStep(t, 1))));
    expect(seen).toEqual([200, 300, 400]);
    expect(pct(zoomStep(t, -1))).toBe(300);
    for (let i = 0; i < 20; i++) t = zoomStep(t, 1);
    expect(pct(t)).toBe(1600);
  });

  it("never steps out to a larger zoom below the smallest step", () => {
    const tiny = fitView({ ...size, imageW: 60000, imageH: 40000 });
    expect(zoomStep(tiny, -1)).toEqual(tiny);
    expect(pct(zoomStep(tiny, 1))).toBe(6.25);
    expect(zoomAt(tiny, 0.0001, 0, 0)).toEqual(tiny);
    expect(pct(zoomAt(tiny, 1000, 0, 0))).toBe(1600);
  });

  // TC-UNIT-VIEW-005
  it("pans by 10 % / 50 % of the canvas, clamps, and is disabled at Fit", () => {
    expect(panBy(fit, 50, 50)).toEqual(fit);
    expect(panByKey(fit, "ArrowRight", false)).toEqual(fit);
    const t = zoomPreset(fit, "double");
    expect(panByKey(t, "ArrowRight", false).tx).toBeCloseTo(t.tx - 100, 9);
    expect(panByKey(t, "ArrowLeft", true).tx).toBeCloseTo(t.tx + 500, 9);
    expect(panByKey(t, "ArrowDown", false).ty).toBeCloseTo(t.ty - 80, 9);
    expect(panByKey(t, "ArrowUp", true).ty).toBeCloseTo(t.ty + 400, 9);
    expect(panBy(t, 1e9, 0).tx).toBe(1000 - 250);
  });
});
