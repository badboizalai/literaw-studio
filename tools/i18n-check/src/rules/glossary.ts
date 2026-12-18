// I18N-GLOSSARY (SPEC-F05 REQ-F05-24, FR-163): check forbidden/preferred terms from locales/_glossary_rules.json.
import { existsSync, readFileSync } from "node:fs";

export interface GlossaryForbidRule {
  id?: string;
  locale: string;
  pattern: string;
  flags?: string;
  unless?: string;
  preferred?: string;
  note?: string;
}

export interface GlossaryRules {
  forbid: GlossaryForbidRule[];
}

export interface GlossaryViolation {
  key: string;
  rule: GlossaryForbidRule;
  match: string;
}

/** Load glossary rules JSON, or undefined when the file does not exist. */
export function loadGlossaryRules(filePath: string): GlossaryRules | undefined {
  if (!existsSync(filePath)) return undefined;
  const raw = JSON.parse(readFileSync(filePath, "utf8")) as Partial<GlossaryRules>;
  return { forbid: Array.isArray(raw.forbid) ? raw.forbid : [] };
}

/** Check flattened key-value entries of a locale against glossary forbid rules. */
export function checkGlossary(
  locale: string,
  entries: Map<string, string>,
  rules: GlossaryRules,
): GlossaryViolation[] {
  const compiled = rules.forbid
    .filter((r) => r.locale === locale)
    .map((rule) => ({
      rule,
      re: new RegExp(rule.pattern, rule.flags ?? "i"),
      unless: rule.unless ? new RegExp(rule.unless, "gi") : undefined,
    }));
  if (compiled.length === 0) return [];

  const out: GlossaryViolation[] = [];
  for (const [key, value] of entries) {
    if (key.endsWith(".guide_anchor")) continue;
    for (const c of compiled) {
      const cleaned = c.unless ? value.replace(c.unless, " ") : value;
      const m = c.re.exec(cleaned);
      if (m) out.push({ key, rule: c.rule, match: m[0] });
    }
  }
  return out;
}
