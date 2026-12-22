// PHÁC THẢO hợp đồng TS — SPEC-U04. Vị trí: ui/src/lib/canvas/**.
// Kiểu IPC (dev_set_viewport, dev_compare_set, PreviewFrameEvent) sinh bởi tauri-specta — KHÔNG viết tay.
import type { ToolKey } from "../../SPEC-F05-i18n-tooltip-foundation/contracts/i18n_api";
import type { CanvasTool } from "../../SPEC-U03-develop-panels-controls/contracts/devui_types";

// ───────── Viewport ─────────
/** Biến đổi ảnh (pixel khung V, sau crop) → CSS px của canvas. */
export interface ViewTransform {
  /** CSS px trên 1 pixel ảnh. 100 % ⇔ scale = 1 / devicePixelRatio. */
  scale: number;
  tx: number; ty: number;       // CSS px
  imageW: number; imageH: number;
  canvasCssW: number; canvasCssH: number; dpr: number;
}
export type ZoomPreset = "fit" | "fill" | "actual" | "double";
/** Bậc zoom (tỉ lệ pixel thiết bị / pixel ảnh) cho Ctrl+/Ctrl−. */
export const ZOOM_STEPS = [1/16, 1/8, 1/4, 1/3, 1/2, 2/3, 1, 2, 3, 4, 6, 8, 12, 16] as const;
export declare function zoomAbout(t: ViewTransform, newZoom: number, cssX: number, cssY: number): ViewTransform;
export declare function clampPan(t: ViewTransform, minVisible: 0.25): ViewTransform;
export declare function cssToImage(t: ViewTransform, x: number, y: number): [number, number];
export declare function imageToCss(t: ViewTransform, u: number, v: number): [number, number];
/** zoom hiển thị cho thanh trạng thái U01 (%, theo pixel thiết bị). */
export declare function zoomPercent(t: ViewTransform): number;

// ───────── So sánh ─────────
export type CompareMode = "off" | "split" | "side_by_side";
export type CompareBase = "original" | "pre_retouch";
export interface CompareState {
  mode: CompareMode;
  peek: boolean;                 // đang giữ "\"
  orientation: "vertical" | "horizontal";
  divider: number;               // 0..1
  base: CompareBase;             // pre_retouch chỉ ở module retouch
}
/** Nhớ theo imageId trong phiên (REQ-U04-14) — không persist. */
export interface CompareStore {
  get(imageId: string): CompareState;
  set(imageId: string, patch: Partial<CompareState>): void;
}

// ───────── API canvas cho module khác ─────────
export interface ImageCanvasApi {
  zoomTo(p: ZoomPreset): void;
  zoomStep(dir: 1 | -1): void;
  toggleFitActual(atCss?: [number, number]): void;  // phím Z
  toggleClipping(): void;                           // J, chỉ báo histogram U03
  readonly clipping: boolean;
  readonly transform: ViewTransform;
  readonly compare: CompareState;
}

// ───────── Lớp & công cụ ─────────
export type CanvasLayer = "image" | "clipping" | "mask" | "tool" | "labels";  // thứ tự cố định REQ-U04-17
export interface CanvasToolHost {
  activate(tool: CanvasTool): void;     // công cụ trước nhận deactivate
  deactivate(): void;
  readonly active: CanvasTool | null;
  /** Chuẩn hóa khung V ↔ CSS; sai số ≤ 0,5 px ảnh (REQ-U04-18). */
  toImage(cssX: number, cssY: number): { u: number; v: number };
  toCss(u: number, v: number): [number, number];
  requestDraw(): void;
}
export interface ViewControlKeys {
  peek: ToolKey; split: ToolKey; sideBySide: ToolKey; divider: ToolKey; base: ToolKey;
  fit: ToolKey; clipping: ToolKey;
}
// peek (giữ "\") dùng tool-leaf của hành động U01 `view.before_after` (CHG-0033).
export const VIEW_KEYS: ViewControlKeys = {
  peek: "view.compare.before_after", split: "view.compare.split", sideBySide: "view.compare.side_by_side",
  divider: "view.compare.divider", base: "view.compare.base", fit: "view.zoom.fit", clipping: "view.clipping.warning",
};
