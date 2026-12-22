// Pure ESM, no Svelte imports: shared by the UI and `i18n-check` (help-lint-rules.md §2).

export interface SectionLabels {
  when: string;
  typical: string;
  pitfall: string;
}

export interface LongSections {
  what: string;
  when?: string;
  typical?: string;
  pitfall?: string;
  /** No label, or labels out of order: show `raw` as one block. */
  unstructured: boolean;
  raw: string;
}

const NAMES = ["when", "typical", "pitfall"] as const;

export function parseLong(raw: string, sectionLabels: SectionLabels): LongSections {
  const text = raw.normalize("NFC");
  const found = NAMES.flatMap((name) => {
    const label = sectionLabels[name].normalize("NFC").replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    // A label only counts at the start of the text, a line or a sentence.
    const m = new RegExp(`(?<=(?:^|[.\\n])\\s*)${label}:`, "iu").exec(text);
    return m ? [{ name, start: m.index, end: m.index + m[0].length }] : [];
  });

  if (!found.length || found.some((f, i) => i > 0 && f.start < found[i - 1].start)) {
    return { what: text.trim(), unstructured: true, raw };
  }

  const out: LongSections = { what: text.slice(0, found[0].start).trim(), unstructured: false, raw };
  found.forEach((f, i) => {
    out[f.name] = text.slice(f.end, found[i + 1]?.start).trim();
  });
  return out;
}
