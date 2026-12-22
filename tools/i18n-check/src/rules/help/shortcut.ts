// HELP-SHORTCUT (SPEC-U05 REQ-U05-15): keys written in tooltip text match the shortcut registry.
import type { Diagnostic } from "../../check.ts";
import { diag, toolLeaves, type Locales } from "./uiKey.ts";

/** build/shortcuts.json; `keys` are `KeyboardEvent.code` combos. */
export type ShortcutDump = { actionId: string; keys: string[]; toolKey: string }[];

const PATTERN = /(?<!\p{L})(?:Phím(?: tắt)?|Key|Shortcut):\s*([^\s,;]+)/giu;
const NAMES: Record<string, string> = { Backslash: "\\", Slash: "/", Comma: ",", Period: "." };

const shown = (combo: string) =>
  combo
    .split("+")
    .map((p) => NAMES[p] ?? p.replace(/^(?:Key|Digit)(?=.$)/, ""))
    .join("+")
    .toLowerCase();

export function helpShortcut(locales: Locales, shortcuts: ShortcutDump): Diagnostic[] {
  const keys = new Map<string, Set<string>>();
  for (const a of shortcuts) {
    const set = keys.get(a.toolKey) ?? new Set();
    for (const k of a.keys) set.add(shown(k));
    keys.set(a.toolKey, set);
  }
  const out: Diagnostic[] = [];
  for (const doc of Object.values(locales)) {
    for (const [key, node] of toolLeaves(doc.tree)) {
      for (const field of ["tooltip_short", "tooltip_long"]) {
        const text = node[field];
        if (typeof text !== "string") continue;
        for (const [, raw] of text.normalize("NFC").matchAll(PATTERN)) {
          const written = raw.replace(/(?<=.)[.)]+$/, ""); // sentence punctuation, but "." alone is a key
          if (keys.get(key)?.has(written.toLowerCase())) continue;
          const have = [...(keys.get(key) ?? [])].join(", ") || "none";
          out.push(diag("HELP-SHORTCUT", "warn", doc, `${key}.${field}`, `text says '${written}', registry has: ${have}`));
        }
      }
    }
  }
  return out;
}
