// ViewTransform → `dev_set_viewport` (≤ 1/khung, settled sau 120 ms) và pan/zoom bằng chuột, phím, cuộn (REQ-U04-06/-07).
import { commands, type CanvasPx, type RenderQuality } from "../ipc/bindings";
import { unwrap } from "../ipc/client";
import { cssToImage, type ViewTransform } from "./transform";
import { panBy, panByKey, zoomAt, type ArrowKey } from "./zoom";

export interface ViewportParams {
  sessionId: string;
  x: number;
  y: number;
  w: number;
  h: number;
  zoom: number;
  canvasPx: CanvasPx;
  quality: RenderQuality;
}
export type SendViewport = (params: ViewportParams) => unknown;

export const sendViewport: SendViewport = ({ sessionId, x, y, w, h, zoom, canvasPx, quality }) =>
  unwrap(commands.devSetViewport(sessionId, x, y, w, h, zoom, canvasPx, quality));

const SETTLE_MS = 120;

/** x/y/w/h = phần ảnh (pixel L0 khung V) đang thấy trong canvas. */
export function viewportParams(sessionId: string, t: ViewTransform, quality: ViewportParams["quality"]): ViewportParams {
  const [u0, v0] = cssToImage(t, 0, 0);
  const [u1, v1] = cssToImage(t, t.canvasCssW, t.canvasCssH);
  // Sai số dấu phẩy động không được nở vùng thêm 1 px.
  const x = Math.max(Math.floor(u0 + 1e-6), 0);
  const y = Math.max(Math.floor(v0 + 1e-6), 0);
  return {
    sessionId,
    x,
    y,
    w: Math.min(Math.ceil(u1 - 1e-6), t.imageW) - x,
    h: Math.min(Math.ceil(v1 - 1e-6), t.imageH) - y,
    zoom: t.scale * t.dpr,
    canvasPx: { w: Math.round(t.canvasCssW * t.dpr), h: Math.round(t.canvasCssH * t.dpr) },
    quality,
  };
}

export function createViewportSync(sessionId: string, send: SendViewport) {
  let view: ViewTransform;
  let raf = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function emit(quality: ViewportParams["quality"]) {
    try {
      const params = viewportParams(sessionId, view, quality);
      if (params.w > 0 && params.h > 0 && params.canvasPx.w > 0 && params.canvasPx.h > 0) await send(params);
    } catch (e) {
      console.warn(e);
    }
  }
  function dispose() {
    cancelAnimationFrame(raf);
    clearTimeout(timer);
    raf = 0;
  }

  return {
    push(next: ViewTransform) {
      view = next;
      clearTimeout(timer);
      raf ||= requestAnimationFrame(() => {
        raf = 0;
        void emit("interactive");
      });
      timer = setTimeout(() => {
        dispose(); // tab ẩn: rAF còn treo thì bỏ, chỉ gửi settled
        void emit("settled");
      }, SETTLE_MS);
    },
    dispose,
  };
}

export interface NavigationPort {
  view(): ViewTransform | undefined;
  setView(view: ViewTransform): void;
  /** Công cụ canvas đang giữ con trỏ: kéo thuộc về nó (Space+kéo do CanvasToolHost lo). */
  toolActive?(): boolean;
}

const ARROWS = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"];

/** Gắn vào phần tử bao canvas. `cursor()` = vị trí con trỏ (CSS px trong khung) cho phím Z. */
export function attachNavigation(el: HTMLElement, port: NavigationPort) {
  const abort = new AbortController();
  let cursor: [number, number] | undefined;
  let drag: { id: number; x: number; y: number } | undefined;
  if (!el.hasAttribute("tabindex")) el.tabIndex = 0; // phím mũi tên là phím cục bộ (REQ-U04-22)

  const on = <K extends keyof HTMLElementEventMap>(type: K, fn: (e: HTMLElementEventMap[K]) => void) =>
    el.addEventListener(type, fn, { signal: abort.signal, passive: false });
  const at = (e: MouseEvent): [number, number] => {
    const box = el.getBoundingClientRect();
    return [e.clientX - box.left, e.clientY - box.top];
  };
  const apply = (next: (t: ViewTransform) => ViewTransform) => {
    const view = port.view();
    if (!view) return false;
    const moved = next(view);
    if (moved !== view) port.setView(moved);
    return moved !== view;
  };

  on("pointerdown", (e) => {
    if (e.button !== 0 || port.toolActive?.() || (e.target as Element).closest("button, input, select")) return;
    const [x, y] = at(e);
    drag = { id: e.pointerId, x, y };
    el.setPointerCapture?.(e.pointerId);
    el.focus();
  });
  on("pointermove", (e) => {
    const [x, y] = (cursor = at(e));
    if (!drag || drag.id !== e.pointerId) return;
    const { x: fromX, y: fromY } = drag;
    apply((t) => panBy(t, x - fromX, y - fromY));
    drag = { id: e.pointerId, x, y };
  });
  const end = () => (drag = undefined);
  on("pointerup", end);
  on("pointercancel", end);
  on("pointerleave", () => (cursor = undefined));
  on("wheel", (e) => {
    e.preventDefault(); // Ctrl+cuộn không được zoom cả webview
    const line = e.deltaMode === 1 ? 16 : 1;
    const dx = e.deltaX * line;
    const dy = e.deltaY * line;
    if (e.ctrlKey) apply((t) => zoomAt(t, t.scale * t.dpr * 2 ** (-dy / 200), ...at(e)));
    else if (e.shiftKey) apply((t) => panBy(t, -(dx || dy), 0));
    else apply((t) => panBy(t, -dx, -dy));
  });
  on("keydown", (e) => {
    if (e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey || !ARROWS.includes(e.key)) return;
    if ((e.target as Element).closest("input, select")) return;
    if (apply((t) => panByKey(t, e.key as ArrowKey, e.shiftKey))) e.preventDefault();
  });

  return { cursor: () => cursor, detach: () => abort.abort() };
}
