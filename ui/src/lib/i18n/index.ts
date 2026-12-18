// Temporary static i18n (SPEC-F00). Paraglide replaces this in SPEC-F05.
import vi from "../../../../locales/vi.json";
import en from "../../../../locales/en.json";

export type Locale = "vi" | "en";
const catalogs: Record<Locale, unknown> = { vi, en };

/** Resolve a dotted key (e.g. `common.shell.placeholder.label`) in the given locale. */
export function t(key: string, locale: Locale = "vi"): string {
  let node: unknown = catalogs[locale];
  for (const part of key.split(".")) {
    if (node === null || typeof node !== "object") return key;
    node = (node as Record<string, unknown>)[part];
  }
  return typeof node === "string" ? node : key;
}
