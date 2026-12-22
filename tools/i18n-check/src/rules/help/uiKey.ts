// HELP-UI-KEY (SPEC-U05 REQ-U05-01/-14), plus the locale helpers shared by the HELP-* rules.
import type { Diagnostic } from "../../check.ts";

export interface LocaleDoc {
  file: string;
  tree: unknown;
  /** dotted path -> line, from `locate()` */
  lines: Map<string, number>;
}
export type Locales = Record<string, LocaleDoc>;

const FIELDS = ["label", "tooltip_short", "tooltip_long", "guide_anchor"];

/** Tool-leaves (objects with a string `label`) by dotted path. */
export function toolLeaves(tree: unknown, prefix = "", out = new Map<string, Record<string, unknown>>()) {
  if (tree !== null && typeof tree === "object" && !Array.isArray(tree)) {
    const rec = tree as Record<string, unknown>;
    if (prefix && typeof rec.label === "string") out.set(prefix, rec);
    for (const [k, v] of Object.entries(rec)) toolLeaves(v, prefix ? `${prefix}.${k}` : k, out);
  }
  return out;
}

export function diag(code: string, level: Diagnostic["level"], doc: LocaleDoc, path: string, message: string): Diagnostic {
  const line = doc.lines.get(path);
  return { code, level, file: doc.file, message: `'${path}': ${message}`, ...(line ? { line } : {}) };
}

/** `keys` is the content of build/help-keys.json. */
export function helpUiKey(locales: Locales, keys: string[]): Diagnostic[] {
  const out: Diagnostic[] = [];
  for (const doc of Object.values(locales)) {
    const leaves = toolLeaves(doc.tree);
    for (const key of keys) {
      const node = leaves.get(key);
      const missing = FIELDS.filter((f) => {
        const v = node?.[f];
        return typeof v !== "string" || !v.trim();
      });
      if (missing.length) out.push(diag("HELP-UI-KEY", "error", doc, key, `UI key lacks ${missing.join(", ")}`));
    }
  }
  return out;
}
