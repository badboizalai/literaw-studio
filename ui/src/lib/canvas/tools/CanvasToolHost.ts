// Một công cụ trên ảnh tại một thời điểm, đổi tọa độ CSS ↔ V chuẩn hóa, Space tạm pan — REQ-U04-18.
// Khi công cụ `wantsUncropped`, khung đang hiển thị là khung P nên u/v chuẩn hóa theo P.
import type { ToolKey } from "../../i18n/keys.gen";
import { cssToImage, imageToCss, type ViewTransform } from "../transform";
import { panBy } from "../zoom";

// CanvasPointer/CanvasTool theo SPEC-U03 contracts/devui_types.ts.
export interface CanvasPointer {
  u: number;
  v: number;
  buttons: number;
  shift: boolean;
  alt: boolean;
  pressure?: number;
}
export interface CanvasTool {
  id: "wb_picker" | "hsl_tat" | "crop" | "straighten" | "heal" | "skin_dnb" | "liquify";
  toolKey: ToolKey;
  cursor: "crosshair" | "ns-resize" | "move" | "default";
  wantsUncropped?: boolean;
  onPointerDown(p: CanvasPointer): void;
  onPointerMove(p: CanvasPointer): void;
  onPointerUp(p: CanvasPointer): void;
  onPointerCancel?(): void;
  onKey(e: KeyboardEvent): boolean;
  draw(ctx: CanvasRenderingContext2D, toCss: (u: number, v: number) => [number, number]): void;
  /** AC-U04-13: gọi khi công cụ khác thay thế hoặc khi thoát. */
  deactivate?(): void;
}

export interface CanvasHostPort {
  view(): ViewTransform | undefined;
  setView(view: ViewTransform): void;
  redraw(): void;
}

const clamp01 = (n: number) => Math.min(Math.max(n, 0), 1);

export class CanvasToolHost {
  #active: CanvasTool | null = null;
  #port: CanvasHostPort | undefined;
  #listeners = new Set<(tool: CanvasTool | null) => void>();
  #space = false;
  /** Cử chỉ đang giữ nút; chủ của nó được chốt lúc nhấn. */
  #drag: { id: number; pan: boolean; x: number; y: number } | undefined;

  get active(): CanvasTool | null {
    return this.#active;
  }

  activate(tool: CanvasTool): void {
    this.#switch(tool);
  }

  deactivate(): void {
    this.#switch(null);
  }

  #switch(tool: CanvasTool | null) {
    if (tool === this.#active) return;
    const old = this.#active;
    this.#active = tool;
    this.#drag = undefined;
    this.#space = false;
    old?.deactivate?.();
    this.#listeners.forEach((fn) => fn(tool));
    this.requestDraw();
  }

  subscribe(fn: (tool: CanvasTool | null) => void): () => void {
    this.#listeners.add(fn);
    return () => this.#listeners.delete(fn);
  }

  toImage(cssX: number, cssY: number): { u: number; v: number } {
    const view = this.#port?.view();
    if (!view) return { u: 0, v: 0 };
    const [x, y] = cssToImage(view, cssX, cssY);
    return { u: x / view.imageW, v: y / view.imageH };
  }

  toCss(u: number, v: number): [number, number] {
    const view = this.#port?.view();
    return view ? imageToCss(view, u * view.imageW, v * view.imageH) : [0, 0];
  }

  requestDraw(): void {
    this.#port?.redraw();
  }

  /** Canvas lớp công cụ nối vào đây; trả hàm tháo. */
  attach(el: HTMLElement, port: CanvasHostPort): () => void {
    this.#port = port;
    const abort = new AbortController();
    const on = <K extends keyof HTMLElementEventMap>(type: K, fn: (e: HTMLElementEventMap[K]) => void) =>
      el.addEventListener(type, fn, { signal: abort.signal });
    const at = (e: PointerEvent): [number, number] => {
      const box = el.getBoundingClientRect();
      return [e.clientX - box.left, e.clientY - box.top];
    };
    const pointer = (e: PointerEvent, x: number, y: number): CanvasPointer => {
      const { u, v } = this.toImage(x, y);
      return { u: clamp01(u), v: clamp01(v), buttons: e.buttons, shift: e.shiftKey, alt: e.altKey, pressure: e.pressure };
    };

    on("pointerdown", (e) => {
      if (!this.#active || this.#drag || e.button !== 0 || !port.view()) return;
      const [x, y] = at(e);
      if (!this.#space) {
        const { u, v } = this.toImage(x, y);
        if (u < 0 || u > 1 || v < 0 || v > 1) return; // viền ngoài ảnh
      }
      el.setPointerCapture?.(e.pointerId);
      this.#drag = { id: e.pointerId, pan: this.#space, x, y };
      if (!this.#space) this.#active.onPointerDown(pointer(e, x, y));
    });
    on("pointermove", (e) => {
      const drag = this.#drag;
      if (drag && drag.id !== e.pointerId) return;
      const [x, y] = at(e);
      const view = port.view();
      if (drag?.pan) {
        if (view) port.setView(panBy(view, x - drag.x, y - drag.y));
        drag.x = x;
        drag.y = y;
      } else if (drag || !this.#space) {
        this.#active?.onPointerMove(pointer(e, x, y));
      }
    });
    const end = (e: PointerEvent) => {
      const drag = this.#drag;
      if (drag?.id !== e.pointerId) return;
      this.#drag = undefined;
      if (drag.pan) return;
      if (e.type === "pointercancel" && this.#active?.onPointerCancel) this.#active.onPointerCancel();
      else this.#active?.onPointerUp(pointer(e, ...at(e)));
    };
    on("pointerup", end);
    on("pointercancel", end);
    on("keydown", (e) => {
      if (!this.#active) return;
      if (e.code === "Space") {
        this.#space = true;
        e.preventDefault();
      } else if (this.#active.onKey(e)) {
        e.preventDefault();
        e.stopPropagation();
      } else if (e.code === "Escape") {
        this.deactivate();
      }
    });
    on("keyup", (e) => {
      if (e.code === "Space") this.#space = false;
    });
    on("blur", () => (this.#space = false));

    return () => {
      abort.abort();
      this.#drag = undefined;
      this.#space = false;
      this.#port = undefined;
    };
  }
}
