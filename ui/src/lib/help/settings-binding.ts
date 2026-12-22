import type { HelpController, HelpMode } from "./controller";

export interface TooltipSettings {
  tooltip: { mode: HelpMode; delay_ms: number };
}

/** Applies "Gợi ý khi di chuột" mode and delay now. Mode off keeps `?` and F1 working (controller). */
export function applyTooltipSettings(ctrl: HelpController, s: TooltipSettings) {
  ctrl.setMode(s.tooltip.mode);
  ctrl.setDelay(s.tooltip.delay_ms);
}
