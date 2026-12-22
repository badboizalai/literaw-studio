// HELP-ANCHOR-EN (SPEC-U05 REQ-U05-10): the anchor also exists in the en guide. vi is I18N-ANCHOR (F05).
import type { Diagnostic } from "../../check.ts";
import { guideAnchors } from "../anchor.ts";
import { diag, toolLeaves, type LocaleDoc } from "./uiKey.ts";

export function helpAnchorEn(en: LocaleDoc, guideDir: string, sprint: number): Diagnostic[] {
  const out: Diagnostic[] = [];
  const cache = new Map<string, Set<string> | undefined>();
  for (const [key, node] of toolLeaves(en.tree)) {
    const ga = node.guide_anchor;
    if (typeof ga !== "string" || !ga.includes("#")) continue; // HELP-ANCHOR-FORMAT
    const [file, anchor] = ga.split("#");
    if (!cache.has(file)) cache.set(file, guideAnchors(guideDir, file));
    const found = cache.get(file);
    if (found?.has(anchor)) continue;
    const why = found ? `no heading '#${anchor}' in ${file}.md` : `guide file ${file}.md not found (#${anchor})`;
    out.push(diag("HELP-ANCHOR-EN", sprint >= 8 ? "error" : "warn", en, `${key}.guide_anchor`, why));
  }
  return out;
}
