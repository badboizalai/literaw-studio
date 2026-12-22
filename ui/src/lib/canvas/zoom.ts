// Preset, bậc, phím Z và pan — hàm thuần trên ViewTransform (REQ-U04-03/-04/-07).
import { clampPan, zoomAbout, type ViewTransform } from "./transform";

export type ZoomPreset = "fit" | "fill" | "actual" | "double";
export type ViewSize = Omit<ViewTransform, "scale" | "tx" | "ty">;
export type ArrowKey = "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown";

/** Pixel thiết bị / pixel ảnh, cho Ctrl+/Ctrl−. */
export const ZOOM_STEPS = [1/16, 1/8, 1/4, 1/3, 1/2, 2/3, 1, 2, 3, 4, 6, 8, 12, 16] as const;
const MIN_VISIBLE = 0.25;
const EPS = 1e-9;

const fitScale = (s: ViewSize) => Math.min(s.canvasCssW / s.imageW, s.canvasCssH / s.imageH);

function centred(s: ViewSize, scale: number): ViewTransform {
  return { ...s, scale, tx: (s.canvasCssW - s.imageW * scale) / 2, ty: (s.canvasCssH - s.imageH * scale) / 2 };
}

export const fitView = (s: ViewSize): ViewTransform => centred(s, fitScale(s));

export const isFit = (t: ViewTransform): boolean => Math.abs(t.scale / fitScale(t) - 1) < EPS;

/** Zoom quanh một điểm CSS (mặc định tâm khung), dùng cho preset, bậc và Ctrl+cuộn. */
export function zoomAt(
  t: ViewTransform,
  zoom: number,
  cssX = t.canvasCssW / 2,
  cssY = t.canvasCssH / 2,
): ViewTransform {
  const fit = fitScale(t) * t.dpr;
  // Ảnh rất lớn có Fit < 1/16 nên cận dưới phải hạ theo Fit.
  const z = Math.min(Math.max(zoom, Math.min(ZOOM_STEPS[0], fit)), ZOOM_STEPS[ZOOM_STEPS.length - 1]);
  if (Math.abs(z / fit - 1) < EPS) return fitView(t);
  const next = zoomAbout(t, z, cssX, cssY);
  return z < fit ? centred(t, next.scale) : clampPan(next, MIN_VISIBLE);
}

export function zoomPreset(t: ViewTransform, preset: ZoomPreset, cssX?: number, cssY?: number): ViewTransform {
  if (preset === "fit") return fitView(t);
  const fill = Math.max(t.canvasCssW / t.imageW, t.canvasCssH / t.imageH) * t.dpr;
  return zoomAt(t, { fill, actual: 1, double: 2 }[preset], cssX, cssY);
}

export function zoomStep(t: ViewTransform, dir: 1 | -1, cssX?: number, cssY?: number): ViewTransform {
  const zoom = t.scale * t.dpr;
  const next =
    dir === 1
      ? ZOOM_STEPS.find((s) => s > zoom * (1 + EPS))
      : [...ZOOM_STEPS].reverse().find((s) => s < zoom * (1 - EPS));
  return next === undefined ? t : zoomAt(t, next, cssX, cssY);
}

export function toggleFitActual(t: ViewTransform, atCss?: [number, number]): ViewTransform {
  return isFit(t) ? zoomPreset(t, "actual", ...(atCss ?? [])) : fitView(t);
}

/** Kéo ảnh (dx, dy) CSS px; vô hiệu ở Fit trở xuống. */
export function panBy(t: ViewTransform, dx: number, dy: number): ViewTransform {
  if (t.scale <= fitScale(t) * (1 + EPS)) return t;
  return clampPan({ ...t, tx: t.tx + dx, ty: t.ty + dy }, MIN_VISIBLE);
}

/** Mũi tên di chuyển khung nhìn 10 % (Shift: 50 %), nên ảnh trượt ngược hướng phím. */
export function panByKey(t: ViewTransform, key: ArrowKey, shift: boolean): ViewTransform {
  const f = shift ? 0.5 : 0.1;
  const [x, y] = { ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[key];
  return panBy(t, x * f * t.canvasCssW, y * f * t.canvasCssH);
}
