// Parts of the histogram that act: the clipping indicators (the drag regions come with T-U03-07).
import { DEFAULT_SHORTCUTS, type ShortcutAction } from "../../shell/registry/shortcuts";
import type { HistogramData } from "./decode";

/** DEC-099 on the 8-bit display frame. Shadows is only the necessary condition; U04's overlay is exact. */
export function clipState(h: HistogramData): { highlights: boolean; shadows: boolean } {
  const rgb = [h.r, h.g, h.b];
  return { highlights: rgb.some((c) => c[255] > 0), shadows: rgb.every((c) => c[0] > 0) };
}

/** The `J` action for the shell's ShortcutRegistry; `toggle` is U04's `toggleClipping`. */
export function clippingShortcut(toggle: () => void): ShortcutAction {
  return { ...DEFAULT_SHORTCUTS.find((a) => a.actionId === "view.clipping")!, run: toggle };
}
