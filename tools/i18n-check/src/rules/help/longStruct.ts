// HELP-LONG-STRUCT (SPEC-U05 REQ-U05-04): four labelled parts of >= 10 graphemes each.
import { parseLong, type SectionLabels } from "../../../../../ui/src/lib/help/parseLong.ts";
import type { Diagnostic } from "../../check.ts";
import { graphemeLength } from "../length.ts";
import { diag, toolLeaves, type Locales } from "./uiKey.ts";

const PARTS = ["what", "when", "typical", "pitfall"] as const;

/** `tier12`: keys shown in oneclick/basic; only those become errors from S8. */
export function helpLongStruct(locales: Locales, sprint: number, tier12: ReadonlySet<string>): Diagnostic[] {
  const out: Diagnostic[] = [];
  for (const doc of Object.values(locales)) {
    const labels = (doc.tree as { common?: { tooltip?: Partial<SectionLabels> } }).common?.tooltip;
    if (!labels?.when || !labels.typical || !labels.pitfall) {
      out.push(diag("HELP-LONG-STRUCT", sprint >= 8 ? "error" : "warn", doc, "common.tooltip", "section labels when/typical/pitfall missing"));
      continue;
    }
    for (const [key, node] of toolLeaves(doc.tree)) {
      if (typeof node.tooltip_long !== "string") continue;
      const parsed = parseLong(node.tooltip_long, labels as SectionLabels);
      const bad = parsed.unstructured ? [] : PARTS.filter((p) => graphemeLength(parsed[p] ?? "") < 10);
      if (!parsed.unstructured && !bad.length) continue;
      const why = parsed.unstructured ? "no section labels, or labels out of order" : `missing or < 10 graphemes: ${bad.join(", ")}`;
      const level = sprint >= 8 && tier12.has(key) ? "error" : "warn";
      out.push(diag("HELP-LONG-STRUCT", level, doc, `${key}.tooltip_long`, why));
    }
  }
  return out;
}
