// Đổi tọa độ thuần CSS px ↔ khung V (pixel ảnh sau crop) — SPEC-U04, canvas-layers.md §4.

export interface ViewTransform {
  /** CSS px trên 1 pixel ảnh. 100 % ⇔ scale = 1 / dpr. */
  scale: number;
  tx: number;
  ty: number;
  imageW: number;
  imageH: number;
  canvasCssW: number;
  canvasCssH: number;
  dpr: number;
}

export function cssToImage(t: ViewTransform, x: number, y: number): [number, number] {
  return [(x - t.tx) / t.scale, (y - t.ty) / t.scale];
}

export function imageToCss(t: ViewTransform, u: number, v: number): [number, number] {
  return [u * t.scale + t.tx, v * t.scale + t.ty];
}

/** `newZoom` = pixel thiết bị / pixel ảnh (1 = 100 %); giữ nguyên điểm ảnh tại (cssX, cssY). */
export function zoomAbout(t: ViewTransform, newZoom: number, cssX: number, cssY: number): ViewTransform {
  const scale = newZoom / t.dpr;
  const [u, v] = cssToImage(t, cssX, cssY);
  return { ...t, scale, tx: cssX - u * scale, ty: cssY - v * scale };
}

/** Mỗi trục còn thấy ≥ `minVisible` của ảnh, hoặc của khung nhìn khi ảnh lớn hơn khung. */
export function clampPan(t: ViewTransform, minVisible: number): ViewTransform {
  const axis = (pos: number, image: number, canvas: number) => {
    const size = image * t.scale;
    const need = minVisible * Math.min(size, canvas);
    return Math.min(Math.max(pos, need - size), canvas - need);
  };
  return { ...t, tx: axis(t.tx, t.imageW, t.canvasCssW), ty: axis(t.ty, t.imageH, t.canvasCssH) };
}

/** % theo pixel thiết bị, cho thanh trạng thái. */
export function zoomPercent(t: ViewTransform): number {
  return t.scale * t.dpr * 100;
}
