// Tooltip content of one tool-leaf in the current locale (SPEC-U05 plan §2).
import { locale, t, tTool } from "../i18n";
import { loadLongMessages, longMessagesReady } from "../i18n/adapter.paraglide";
import type { ToolKey } from "../i18n/keys.gen";
import type { ShortcutSpec } from "../shell/registry/shortcuts";
import { parseLong, type LongSections } from "./parseLong";

export interface HelpEntry {
  key: ToolKey;
  label: string;
  short: string;
  long: LongSections;
  guideAnchor: string;
}

const memo = new Map<string, HelpEntry>();

export function getHelpEntry(key: ToolKey): HelpEntry {
  // Reading locale.current first also makes `$derived` callers follow a locale change.
  const id = `${locale.current}:${key}`;
  let entry = memo.get(id);
  if (!entry) {
    // Until the long strings arrive the entry has no long text and is not memoized.
    const ready = longMessagesReady();
    if (!ready) void loadLongMessages().catch(console.warn);
    entry = {
      key,
      label: tTool(key, "label"),
      short: tTool(key, "tooltip_short"),
      long: parseLong(ready ? tTool(key, "tooltip_long") : "", {
        when: t("common.tooltip.when"),
        typical: t("common.tooltip.typical"),
        pitfall: t("common.tooltip.pitfall"),
      }),
      guideAnchor: tTool(key, "guide_anchor"),
    };
    if (ready) memo.set(id, entry);
  }
  return entry;
}

/** Keys of the registry action bound to this tooltip, e.g. "Ctrl+K"; undefined when it has none. */
export function shortcutText(key: ToolKey, actions: readonly ShortcutSpec[]): string | undefined {
  const keys = actions.find((a) => a.toolKey === key && a.keys.length)?.keys;
  // shortcut: physical key codes shown US-layout style; map through Keyboard Layout API if other layouts matter.
  return keys?.map((combo) => combo.replace(/(Key|Digit)(?=\w$)/, "")).join(" / ");
}
