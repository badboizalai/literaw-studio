// Parts of the histogram that act: the clipping indicators and the five drag regions.
import type { ToolKey } from "../../i18n/keys.gen";
import { DEFAULT_SHORTCUTS, type ShortcutAction } from "../../shell/registry/shortcuts";
import type { HistogramData } from "./decode";

/** Dark to bright, left to right (REQ-U03-16). */
export const REGIONS = [
  { path: "/tone/blacks", toolKey: "edit.basic.blacks" },
  { path: "/tone/shadows", toolKey: "edit.basic.shadows" },
  { path: "/exposure/ev", toolKey: "edit.basic.exposure" },
  { path: "/tone/highlights", toolKey: "edit.basic.highlights" },
  { path: "/tone/whites", toolKey: "edit.basic.whites" },
] as const satisfies readonly { path: string; toolKey: ToolKey }[];

/** Index of the region under `x` px of a `width` px graph (five equal bands); -1 outside or without width. */
export function regionAt(x: number, width: number): number {
  const i = Math.floor((x / width) * REGIONS.length);
  return i >= 0 && i < REGIONS.length ? i : -1;
}

/** DEC-099 on the 8-bit display frame. Shadows is only the necessary condition; U04's overlay is exact. */
export function clipState(h: HistogramData): { highlights: boolean; shadows: boolean } {
  const rgb = [h.r, h.g, h.b];
  return { highlights: rgb.some((c) => c[255] > 0), shadows: rgb.every((c) => c[0] > 0) };
}

/** The `J` action for the shell's ShortcutRegistry; `toggle` is U04's `toggleClipping`. */
export function clippingShortcut(toggle: () => void): ShortcutAction {
  return { ...DEFAULT_SHORTCUTS.find((a) => a.actionId === "view.clipping")!, run: toggle };
}
