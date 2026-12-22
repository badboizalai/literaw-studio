// HELP-ANCHOR-FORMAT (SPEC-U05 REQ-U05-10): "NN-slug#anchor", identical in every locale.
import type { Diagnostic } from "../../check.ts";
import { diag, toolLeaves, type Locales } from "./uiKey.ts";

const ANCHOR = /^[0-9]{2}-[a-z0-9-]+#[a-z0-9-]+$/;

export function helpAnchorFormat(locales: Locales, baseLocale = "vi"): Diagnostic[] {
  const out: Diagnostic[] = [];
  const base = toolLeaves(locales[baseLocale].tree);
  for (const [loc, doc] of Object.entries(locales)) {
    for (const [key, node] of toolLeaves(doc.tree)) {
      const ga = node.guide_anchor;
      if (typeof ga !== "string") continue;
      const path = `${key}.guide_anchor`;
      if (!ANCHOR.test(ga)) out.push(diag("HELP-ANCHOR-FORMAT", "error", doc, path, `'${ga}' does not match ${ANCHOR.source}`));
      const vi = base.get(key)?.guide_anchor;
      if (loc !== baseLocale && typeof vi === "string" && vi !== ga) {
        out.push(diag("HELP-ANCHOR-FORMAT", "error", doc, path, `'${ga}' differs from ${baseLocale} '${vi}'`));
      }
    }
  }
  return out;
}
