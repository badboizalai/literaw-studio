// PHÁC THẢO hợp đồng TS — SPEC-F05. Vị trí: ui/src/lib/i18n/*, ui/src/lib/help/*.

// ───────── keys.gen.ts (@generated từ locales/vi.json bởi tools/gen-i18n-types) ─────────
export type MessageKey =
  | "edit.basic.exposure.label" | "edit.basic.exposure.tooltip_short" /* … mọi lá … */
  | "common.error.decode_corrupt" | "common.tooltip.guide_link";
export type ToolKey = "edit.basic.exposure" | "edit.mode.oneclick" /* … mọi tool-leaf … */;
export type ToolField = "label" | "tooltip_short" | "tooltip_long" | "guide_anchor";
export type LocaleId = "vi" | "en" | (string & {});   // mở cho zh-CN, vi-XA

// ───────── facade (index.ts) ─────────
export type Params = Record<string, string | number>;
export interface I18n {
  /** Locale hiện hành — rune; đọc trong template để reactive. */
  readonly locale: { readonly current: LocaleId };
  t(key: MessageKey, params?: Params): string;
  tTool(key: ToolKey, field: ToolField, params?: Params): string;
  has(key: string): boolean;
  /** Không reload; cập nhật html[lang]; persist qua settings_set; phát settings://changed. */
  setLocale(id: LocaleId): Promise<void>;
  available(): Array<{ id: LocaleId; name: string; release: boolean }>;
  fmt: {
    number(n: number, opts?: Intl.NumberFormatOptions): string;   // vi: 1.234,5
    date(d: Date | number, style?: "short" | "medium" | "long"): string; // vi: 01/03/2026
    time(d: Date | number): string;                                 // vi: 14:30
    bytes(n: number): string;                                       // base 1024, KB/MB/GB
  };
}
/** Adapter thư viện (Paraglide | i18next). Component KHÔNG import adapter trực tiếp. */
export interface I18nAdapter {
  load(id: LocaleId): Promise<void>;
  lookup(id: LocaleId, key: string): ((p?: Params) => string) | undefined;
}
/** Fallback (REQ-F05-07): current → meta.fallback (en) → dev: ⟦key⟧ / prod: en; warn 1 lần/key. */
export type MissingKeyReporter = (key: string, locale: LocaleId) => void; // → app_log_frontend (F06)

// ───────── help/controller.ts (state machine thuần, inject clock) ─────────
export type HelpMode = "on" | "shift" | "off";            // settings.tooltip.mode
export interface HelpConfig { mode: HelpMode; delayMs: number /*400, 0..1500*/; longDelayMs: 1200; warmupMs: 600; bridgePx: 8 }
export type HelpLevel = 0 | 1 | 2;
export type HelpEvent =
  | { type: "enter"; target: HelpTarget } | { type: "leave"; target: HelpTarget }
  | { type: "focus"; target: HelpTarget } | { type: "blur"; target: HelpTarget }
  | { type: "enterTooltip" } | { type: "leaveTooltip" }
  | { type: "key"; key: "Shift" | "F1" | "Escape"; shift?: boolean }
  | { type: "clickHelpIcon"; target: HelpTarget }
  | { type: "suppress"; reason: "drag" | "menu" | "brush"; on: boolean }
  | { type: "tick"; now: number };
export interface HelpTarget {
  key: ToolKey;
  el: HTMLElement;
  disabled?: boolean;
  disabledReasonKey?: MessageKey;      // TT-06
  shortcut?: string[];                 // ["Ctrl", "Z"] — từ registry phím tắt (U09)
  slider?: { defaultValue: number; format: (v: number) => string }; // TT-07, từ ParamMeta (P02)
}
export interface HelpState { level: HelpLevel; target: HelpTarget | null; lastCloseAt: number }
export interface HelpController {
  dispatch(e: HelpEvent): void;
  subscribe(fn: (s: HelpState) => void): () => void;
  configure(c: Partial<HelpConfig>): void;
}
export declare function createHelpController(clock: { now(): number; setTimeout: typeof setTimeout; clearTimeout: typeof clearTimeout }): HelpController;

// ───────── help/help.action.ts & HelpTip.svelte ─────────
// <HelpTip key="edit.basic.exposure" shortcut={["E"]} slider={{defaultValue:0, format}}> <Slider …/> </HelpTip>
// <button use:help={{ key: "edit.mode.oneclick" }}>…</button>
// Sự kiện tầng 3: window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor: "03-chinh-sua-co-ban#che-do-su-dung" } }))
export interface HelpOpenGuideDetail { anchor: string; sourceKey: ToolKey }
