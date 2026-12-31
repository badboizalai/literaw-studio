// Deterministic RGBA frames for the canvas tests.

/** 1 px black/white checkerboard RGBA8 for 100 % / 200 % pixel-exact verification (TC-E2E-VIEW-001). */
export function makeCheckerboard(w: number, h: number): number[] {
  const rgba = new Array<number>(w * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const v = (x + y) % 2 === 0 ? 255 : 0;
      const i = (y * w + x) * 4;
      rgba[i] = v;
      rgba[i + 1] = v;
      rgba[i + 2] = v;
      rgba[i + 3] = 255;
    }
  }
  return rgba;
}

/**
 * Distinct per-pixel Before vs After pattern for split-view pixel-exact (TC-E2E-VIEW-003) and peek (TC-E2E-022).
 * Adjacent pixels differ so a one-pixel shift can be detected.
 */
export function makeComparePattern(w: number, h: number, variant: "before" | "after"): number[] {
  const rgba = new Array<number>(w * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      if (variant === "before") {
        rgba[i] = 20 + ((x * 3) % 60);
        rgba[i + 1] = 60 + ((y * 3) % 80);
        rgba[i + 2] = 180 + ((x + y) % 70);
      } else {
        rgba[i] = 190 + ((x * 3) % 60);
        rgba[i + 1] = 90 + ((y * 3) % 80);
        rgba[i + 2] = 25 + ((x + y) % 60);
      }
      rgba[i + 3] = 255;
    }
  }
  return rgba;
}

/**
 * Image with a high-contrast target block centered at (cx, cy) of radius `r` px (pure green on dark gray),
 * used to verify cursor-anchored `Z` zoom (TC-E2E-VIEW-002) and mask edge alignment (TC-E2E-VIEW-004).
 */
export function makeTargetImage(
  w: number,
  h: number,
  cx: number,
  cy: number,
  rx: number,
  ry: number,
  shape: "rect" | "ellipse" = "ellipse",
): number[] {
  const rgba = new Array<number>(w * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const dx = (x + 0.5 - cx) / rx;
      const dy = (y + 0.5 - cy) / ry;
      const inside = shape === "rect" ? Math.abs(dx) <= 1 && Math.abs(dy) <= 1 : dx * dx + dy * dy <= 1;
      const i = (y * w + x) * 4;
      if (inside) {
        rgba[i] = 20;
        rgba[i + 1] = 220;
        rgba[i + 2] = 40;
      } else {
        rgba[i] = 40;
        rgba[i + 1] = 40;
        rgba[i + 2] = 50;
      }
      rgba[i + 3] = 255;
    }
  }
  return rgba;
}
