import { describe, expect, it } from "vitest";
import {
  clampPan,
  cssToImage,
  imageToCss,
  zoomAbout,
  zoomPercent,
  type ViewTransform,
} from "../../src/lib/canvas/transform";

const DPRS = [1, 1.25, 1.5, 2];

function view(over: Partial<ViewTransform> = {}): ViewTransform {
  return {
    scale: 1,
    tx: 0,
    ty: 0,
    imageW: 6000,
    imageH: 4000,
    canvasCssW: 1200,
    canvasCssH: 800,
    dpr: 1,
    ...over,
  };
}

/** mulberry32: PRNG có seed (canvas-layers.md §4). */
function prng(seed: number): () => number {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t ^= t + Math.imul(t ^ (t >>> 7), 61 | t);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

describe("transform", () => {
  // TC-UNIT-VIEW-002
  it.each(DPRS)("100 % maps 1 image pixel to 1 device pixel at DPR %s", (dpr) => {
    const t = view({ scale: 1 / dpr, dpr, tx: 3, ty: 4 });
    const [x0, y0] = imageToCss(t, 10, 20);
    const [x1, y1] = imageToCss(t, 11, 21);
    expect((x1 - x0) * dpr).toBeCloseTo(1, 9);
    expect((y1 - y0) * dpr).toBeCloseTo(1, 9);
    expect(zoomPercent(t)).toBeCloseTo(100, 9);
  });

  it("round-trips CSS and image coordinates within 0.5 image px", () => {
    const rnd = prng(42);
    for (const dpr of DPRS) {
      for (let i = 0; i < 50; i++) {
        const t = view({ scale: 0.05 + rnd() * 8, tx: rnd() * 2000 - 1000, ty: rnd() * 2000 - 1000, dpr });
        const u = rnd() * t.imageW;
        const v = rnd() * t.imageH;
        const [u2, v2] = cssToImage(t, ...imageToCss(t, u, v));
        expect(Math.hypot(u2 - u, v2 - v)).toBeLessThanOrEqual(0.5);
      }
    }
  });

  // TC-UNIT-VIEW-003
  it.each(DPRS)("zoomAbout keeps the image point under the cursor at DPR %s", (dpr) => {
    const t = view({ scale: 0.2, tx: 7, ty: -3, dpr });
    const before = cssToImage(t, 640, 210);
    const z = zoomAbout(t, 1, 640, 210);
    expect(z.scale).toBeCloseTo(1 / dpr, 12);
    const [x, y] = imageToCss(z, ...before);
    expect(x).toBeCloseTo(640, 6);
    expect(y).toBeCloseTo(210, 6);
  });

  // TC-UNIT-VIEW-005
  it("clampPan stops while 25 % is still visible", () => {
    // 200 %: ảnh 12000×8000 CSS lớn hơn canvas → 25 % khung nhìn (300×200) còn phủ ảnh.
    const far = clampPan(view({ scale: 2, tx: 99999, ty: -99999 }), 0.25);
    expect(far.tx).toBe(1200 - 300);
    expect(far.ty).toBe(200 - 8000);
    // ảnh nhỏ hơn canvas: 25 % ảnh (100×50) còn thấy.
    const small = view({ scale: 1, imageW: 400, imageH: 200 });
    expect(clampPan({ ...small, tx: -99999, ty: 99999 }, 0.25)).toMatchObject({ tx: -300, ty: 750 });
    const inside = view({ scale: 2, tx: -100, ty: -50 });
    expect(clampPan(inside, 0.25)).toEqual(inside);
  });
});
