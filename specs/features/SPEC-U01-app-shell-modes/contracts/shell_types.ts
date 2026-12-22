// PHÁC THẢO hợp đồng TS — SPEC-U01. Vị trí: ui/src/lib/shell/**.
// Kiểu IPC (settings, app_get_info…) sinh bởi tauri-specta (F04) — KHÔNG viết tay ở đây; chỉ kiểu thuần UI.
import type { ToolKey, MessageKey } from "../../SPEC-F05-i18n-tooltip-foundation/contracts/i18n_api";

// ───────── Chế độ & module ─────────
export type UiLevel = "oneclick" | "basic" | "advanced";            // khớp key edit.mode.{oneclick,basic,advanced}
export const UI_LEVEL_ORDER: Record<UiLevel, number> = { oneclick: 0, basic: 1, advanced: 2 };
export type ModuleId = "library" | "edit" | "retouch" | "effects" | "export"; // khớp common.nav.* / common.module.*
export type RegionId = "top" | "left" | "main" | "right" | "filmstrip" | "status";

// ───────── PanelRegistry (REQ-U01-04..07) ─────────
export interface PanelDescriptor {
  id: string;                      // "edit.basic", "edit.curve", "retouch.skin" …
  module: ModuleId;
  region: "left" | "right";
  minLevel: UiLevel;               // hiển thị khi level ≥ minLevel
  maxLevel?: UiLevel;              // ẩn khi level > maxLevel (vd edit.oneclick, panel-registry.md §2)
  order: number;                   // thứ tự trong vùng
  toolKey: ToolKey;                // tiêu đề panel + tooltip (DEC-007)
  /** Số control tương tác panel đóng góp khi hiển thị ở oneclick (luật panel-registry.md §3). */
  oneclickControls?: number;
  /** Tiền tố JSON Pointer theo params.schema.json (P02) mà panel điều khiển — dùng tính "chỉnh sửa ẩn". vd ["/curve", "/hsl"] */
  paramPaths: string[];
  component: () => Promise<unknown>; // dynamic import (Svelte component)
  disabledReasonKey?: MessageKey;  // panel chưa sẵn sàng / thiếu model AI …
}
export interface PanelRegistry {
  register(d: PanelDescriptor): void;              // dev: assert id duy nhất
  visible(module: ModuleId, level: UiLevel, region: "left" | "right"): PanelDescriptor[];
  /** Nhóm panel đang bị ẩn nhưng có tham số khác mặc định. nonDefault = path lá có mặt trong params sparse. */
  hiddenEdits(module: ModuleId, level: UiLevel, nonDefault: ReadonlySet<string>): { panelId: string; revealLevel: UiLevel }[];
  oneclickControlCount(module: ModuleId): number;  // REQ-U01-06 (test: ≤ 8 cho "edit")
}

// ───────── ShortcutRegistry (REQ-U01-10..13) ─────────
export type ShortcutScope = "global" | ModuleId;
/** Tổ hợp chuẩn hóa: "Ctrl+Shift+Z", "Backslash", "Digit5", "KeyP", "Slash+Shift" (dấu ?) … theo KeyboardEvent.code. */
export type KeyCombo = string;
export interface ShortcutAction {
  actionId: string;                // "edit.undo", "library.rate_5", "shell.toggle_panels" …
  keys: KeyCombo[];                // ≥ 1 tổ hợp; [] = chỉ menu
  scope: ShortcutScope;
  toolKey: ToolKey;                // nhãn + tooltip trong bảng phím tắt
  /** Một-phím (không Ctrl/Alt) → tự động bị chặn khi focus trong ô nhập/IME (REQ-U01-11). */
  allowInTextInput?: boolean;      // chỉ true cho Esc, F1, tổ hợp Ctrl/Alt
  enabledWhen?: () => boolean;
  run: () => void | Promise<void>;
}
export interface ApplyReport { conflicts: Array<{ combo: KeyCombo; a: string; b: string }>; reserved: Array<{ actionId: string; combo: KeyCombo }>; unknownActions: string[] }
export interface ShortcutRegistry {
  /** REQ-U01-28: bảng hiệu lực = (default ⊕ preset) ⊕ overrides; [] = gỡ phím; từ chối xung đột/phím dành riêng. */
  applyOverrides(preset: "literaw" | "lightroom", overrides: Record<string, KeyCombo[]>): ApplyReport;
  listActions(): ShortcutAction[];
  resetAction(actionId: string): void;
  onChange(cb: () => void): () => void;
  register(a: ShortcutAction): void;               // throw nếu xung đột phạm vi (dev/test)
  conflicts(): Array<{ combo: KeyCombo; a: string; b: string }>;
  dispatch(e: KeyboardEvent, ctx: { module: ModuleId; inTextInput: boolean; composing: boolean }): boolean; // true = đã xử lý
  list(locale: string): Array<{ scope: ShortcutScope; actionId: string; label: string; keys: string[] }>;
}

// ───────── Store shell ─────────
export interface PanelState { leftCollapsed: boolean; rightCollapsed: boolean; filmstripCollapsed: boolean; leftWidth: number; rightWidth: number } // width ∈ [240, 480]
export interface ShellStore {
  readonly module: ModuleId;
  readonly level: UiLevel;
  readonly panels: PanelState;
  readonly theme: "dark" | "light" | "auto";
  readonly fontScale: 1 | 1.25 | 1.5;
  setModule(m: ModuleId): void;
  setLevel(l: UiLevel): void;      // KHÔNG gọi command tham số (REQ-U01-05)
  togglePanels(): void;
  resizePanel(side: "left" | "right", px: number): void; // kẹp [240, 480]
}

// ───────── Host toast/dialog (REQ-U01-20) ─────────
export interface ToastSpec { messageKey: MessageKey; params?: Record<string, string | number>; severity: "info" | "warning" | "error" | "fatal"; undo?: () => void }
export interface ToastApi { show(t: ToastSpec): void } // ≤ 3 đồng thời; info/warning tự đóng 3 s
export interface DialogSpec { titleKey: MessageKey; bodyKey: MessageKey; params?: Record<string, string | number>; primaryKey: MessageKey; cancelKey?: MessageKey; danger?: boolean }
export interface DialogApi { confirm(d: DialogSpec): Promise<boolean> }
/** Ánh xạ IpcError (F04) → UI: severity fatal → dialog; còn lại → toast. Không hiển thị `detail`. */
export type ShowIpcError = (e: { code: string; messageKey: MessageKey; params?: Record<string, string | number>; severity: ToastSpec["severity"] }) => void;

// ───────── Mở đường dẫn (REQ-U01-14, -15) ─────────
export type OpenPathsEvent = { paths: string[] };   // event "app://open-paths" (mới) — payload ≤ 16 KB
export type OpenPaths = (paths: string[]) => Promise<"library" | "edit" | "unsupported">;
