// Settings search (REQ-U09-06): vi and en are both indexed, diacritics ignored.
import en from "../../../../locales/en.json";
import vi from "../../../../locales/vi.json";
import type { MessageKey, ToolKey } from "../i18n/keys.gen";
import { fold } from "../text/fold";

export interface SearchHit {
  sectionId: string;
  control?: ToolKey;
  score: number;
}
interface Searchable {
  id: string;
  titleKey: MessageKey;
  keywords: MessageKey[];
  controls: ToolKey[];
}

const at = (tree: unknown, key: string) =>
  key.split(".").reduce<unknown>((node, part) => (node as Record<string, unknown> | undefined)?.[part], tree);

const matches = (q: string, keys: string[]) =>
  [vi, en].some((locale) => keys.some((key) => fold(String(at(locale, key) ?? "")).includes(q)));

/** Tool-leaves at or under `prefix`, so a section picks up controls as later tasks add their keys. */
export function toolKeys(prefix: string, node: unknown = at(vi, prefix)): ToolKey[] {
  if (!node || typeof node !== "object") return [];
  if ("tooltip_short" in node) return [prefix as ToolKey];
  return Object.entries(node).flatMap(([name, child]) => toolKeys(`${prefix}.${name}`, child));
}

/** A matching section title brings all its controls with it; a label outranks a description. */
export function searchSettings(sections: readonly Searchable[], query: string): SearchHit[] {
  const q = fold(query.trim());
  if (!q) return [];
  return sections
    .flatMap((s) => {
      const titled = matches(q, [s.titleKey, ...s.keywords]);
      const hits: SearchHit[] = titled ? [{ sectionId: s.id, score: 3 }] : [];
      for (const control of s.controls) {
        const score = matches(q, [`${control}.label`])
          ? 2
          : titled || matches(q, [`${control}.tooltip_short`, `${control}.tooltip_long`])
            ? 1
            : 0;
        if (score) hits.push({ sectionId: s.id, control, score });
      }
      return hits;
    })
    .sort((a, b) => b.score - a.score);
}
