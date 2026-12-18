// i18n-check core (SPEC-F00 REQ-F00-12). No runtime dependencies.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { guideAnchors } from "./rules/anchor.ts";
import { checkErrorKeys, loadErrorCodes } from "./rules/error-keys.ts";
import { checkGlossary, loadGlossaryRules } from "./rules/glossary.ts";
import { graphemeLength } from "./rules/length.ts";
import { checkParamKeys, collectParamLeaves, parsePendingPaths } from "./rules/params-keys.ts";
import { scanOrphans, type SourceConfig } from "./rules/orphan.ts";
import { parseIcu } from "./rules/placeholder.ts";
import { scanSourceDiacritics, type SourceDiacriticConfig } from "./rules/source-diacritic.ts";
import { emptyReason, locate, validateLocale, validateMeta } from "./schema.ts";

export interface Config {
  baseLocale: string;
  locales: Record<string, string>;
  keyPattern: string;
  placeholderPattern: string;
  control: {
    field: string;
    requiredFields: string[];
    limits: Record<string, { maxChars: number }>;
    exempt?: string[];
    enforce: "warn" | "error";
  };
  todoMarker: string;
  failOnTodoInBaseLocale: boolean;
  source: SourceConfig;
  unicode: { requireNFC: boolean };
  /** SPEC-F05 I18N-ANCHOR: guide dir (vi); the rule is skipped when it does not exist. */
  guide?: { dir: string };
  /** SPEC-F05 I18N-PLACEHOLDER level; "warn" until T-F05-05 fixes existing locale data. */
  placeholder?: { enforce: "warn" | "error" };
  /** SPEC-F05 I18N-SCHEMA/META level; "warn" until T-F05-05 fixes existing locale data. */
  schema?: { enforce: "warn" | "error"; metaFile: string };
  /** SPEC-F05 I18N-GLOSSARY: rules file; skipped when absent. */
  glossary?: { file: string; enforce: "warn" | "error" };
  /** SPEC-F04 REQ-F04-05: error-codes.json contract; skipped when absent. */
  errorCodesContract?: { file: string; enforce: "warn" | "error" };
  /** SPEC-P02 REQ-P02-02 (T-P02-03): x-literaw.i18n of the params schema; skipped when the schema is absent. `enforce` applies to missing keys only. */
  paramsI18n?: { schema: string; pendingDoc: string; noControl: string[]; enforce: "warn" | "error" };
  /** SPEC-F05 REQ-F05-10: SRC-DIACRITIC scan configuration (activated via --scan-source). */
  sourceDiacritic?: SourceDiacriticConfig;
}

export interface CheckOptions {
  scanSource?: boolean;
}

export interface Diagnostic {
  code: string;
  level: "error" | "warn";
  file: string;
  message: string;
  line?: number;
}

/** Flatten nested JSON into dotted key -> string value (non-string leaves are ignored). */
export function flatten(obj: unknown, prefix = "", out = new Map<string, string>()): Map<string, string> {
  if (obj !== null && typeof obj === "object" && !Array.isArray(obj)) {
    for (const [k, v] of Object.entries(obj as Record<string, unknown>)) {
      flatten(v, prefix ? `${prefix}.${k}` : k, out);
    }
  } else if (typeof obj === "string") {
    out.set(prefix, obj);
  }
  return out;
}

/** Objects (by dotted path) that declare the control marker field (e.g. `label`). */
function controls(
  obj: unknown,
  field: string,
  prefix = "",
  out = new Map<string, Record<string, unknown>>(),
) {
  if (obj !== null && typeof obj === "object" && !Array.isArray(obj)) {
    const rec = obj as Record<string, unknown>;
    if (typeof rec[field] === "string" && prefix) out.set(prefix, rec);
    for (const [k, v] of Object.entries(rec)) controls(v, field, prefix ? `${prefix}.${k}` : k, out);
  }
  return out;
}

/** Format detailed orphan & glossary report for `--report`. */
export function formatReport(diags: Diagnostic[]): string {
  const fmt = (d: Diagnostic) => `${d.file}${d.line ? `:${d.line}` : ""}: ${d.level}[${d.code}] ${d.message}`;
  const orphans = diags.filter((d) => d.code === "KEY_UNUSED");
  const glossary = diags.filter((d) => d.code === "GLOSSARY_VIOLATION");
  const lines: string[] = [
    `--- Orphan keys (${orphans.length}) ---`,
    ...orphans.map(fmt),
    `--- Glossary findings (${glossary.length}) ---`,
    ...glossary.map(fmt),
  ];
  return lines.join("\n");
}

export function check(root: string, cfg: Config, opts: CheckOptions = {}): Diagnostic[] {
  const diags: Diagnostic[] = [];
  const add = (code: string, level: "error" | "warn", file: string, message: string, line?: number) =>
    diags.push({ code, level, file, message, ...(line ? { line } : {}) });
  const keyRe = new RegExp(cfg.keyPattern);

  const lineOf: Record<string, Map<string, number>> = {};
  const flat: Record<string, Map<string, string>> = {};
  const trees: Record<string, unknown> = {};
  for (const [loc, rel] of Object.entries(cfg.locales)) {
    try {
      const text = readFileSync(join(root, rel), "utf8");
      trees[loc] = JSON.parse(text);
      lineOf[loc] = locate(text);
      flat[loc] = flatten(trees[loc]);
    } catch (e) {
      add("JSON_INVALID", "error", rel, `cannot parse: ${(e as Error).message}`);
    }
  }
  const schemaLevel = cfg.schema?.enforce ?? "warn";
  let meta: Record<string, { release?: boolean }> = {};
  if (cfg.schema) {
    const mf = cfg.schema.metaFile;
    try {
      const raw: unknown = JSON.parse(readFileSync(join(root, mf), "utf8"));
      for (const i of validateMeta(raw, Object.keys(cfg.locales))) add("META_INVALID", "error", mf, `${i.path}: ${i.message}`);
      meta = raw as typeof meta;
    } catch (e) {
      const missing = (e as NodeJS.ErrnoException).code === "ENOENT";
      add(missing ? "META_MISSING" : "META_INVALID", missing ? schemaLevel : "error", mf, missing ? "file not found" : (e as Error).message);
    }
  }
  const base = flat[cfg.baseLocale];
  if (!base) return diags;

  for (const [loc, map] of Object.entries(flat)) {
    const file = cfg.locales[loc];
    if (cfg.schema) {
      for (const i of validateLocale(trees[loc])) add("SCHEMA_VIOLATION", schemaLevel, file, `${i.path}: ${i.message}`, lineOf[loc]?.get(i.path));
    }
    for (const [k, v] of map) {
      const why = emptyReason(v);
      if (why && v.trim() !== cfg.todoMarker) add("EMPTY_VALUE", "error", file, `'${k}': ${why}`, lineOf[loc]?.get(k));
      if (!keyRe.test(k)) add("KEY_FORMAT", "error", file, `key '${k}' does not match ${cfg.keyPattern}`);
      if (cfg.unicode.requireNFC && v !== v.normalize("NFC")) {
        add("NFC_VIOLATION", "error", file, `value of '${k}' is not NFC`, lineOf[loc]?.get(k));
      }
      const icu = parseIcu(v);
      if ("error" in icu) add("PLACEHOLDER_INVALID", cfg.placeholder?.enforce ?? "error", file, `'${k}': ${icu.error} (escape literal braces as '{...}')`, lineOf[loc]?.get(k));
      if (loc === cfg.baseLocale && v.includes(cfg.todoMarker)) {
        add("TODO_IN_BASE", cfg.failOnTodoInBaseLocale ? "error" : "warn", file, `'${k}' contains ${cfg.todoMarker}`);
      }
    }
    if (loc === cfg.baseLocale) continue;
    for (const k of base.keys()) {
      if (!map.has(k)) add("KEY_PARITY", meta[loc]?.release === false ? "warn" : "error", file, `key '${k}' missing in ${loc}`);
    }
    for (const k of map.keys()) {
      if (!base.has(k)) {
        add("KEY_PARITY", "error", cfg.locales[cfg.baseLocale], `key '${k}' missing in ${cfg.baseLocale} (present in ${loc})`);
      }
    }
    for (const [k, v] of map) {
      const bv = base.get(k);
      if (bv === undefined) continue;
      const pa = parseIcu(bv);
      const pb = parseIcu(v);
      if (!("vars" in pa) || !("vars" in pb)) continue; // reported as PLACEHOLDER_INVALID
      const a = pa.vars.join(",");
      const b = pb.vars.join(",");
      if (a !== b) add("PLACEHOLDER_MISMATCH", "error", file, `'${k}': {${a}} in ${cfg.baseLocale} vs {${b}} in ${loc}`);
    }
  }

  // Tooltip field set (per locale).
  const guideDir = cfg.guide && existsSync(join(root, cfg.guide.dir)) ? join(root, cfg.guide.dir) : undefined;
  const anchors: Record<string, Set<string> | null> = {};
  for (const [loc, tree] of Object.entries(trees)) {
    for (const [path, node] of controls(tree, cfg.control.field)) {
      if (cfg.control.exempt?.includes(path)) continue;
      for (const f of cfg.control.requiredFields) {
        if (typeof node[f] !== "string") {
          add("TOOLTIP_FIELD_MISSING", cfg.control.enforce, cfg.locales[loc], `control '${path}' lacks '${f}'`);
        }
      }
      for (const [f, lim] of Object.entries(cfg.control.limits)) {
        const v = node[f];
        const n = typeof v === "string" ? graphemeLength(v) : 0;
        if (n > lim.maxChars) {
          add("TOOLTIP_TOO_LONG", "error", cfg.locales[loc], `'${path}.${f}' has ${n} graphemes (max ${lim.maxChars})`, lineOf[loc]?.get(`${path}.${f}`));
        }
      }
      const ga = node.guide_anchor;
      if (guideDir && typeof ga === "string" && ga.includes("#")) {
        const [file, anchor] = ga.split("#");
        const found = (anchors[file] ??= guideAnchors(guideDir, file) ?? null);
        const why = found === null ? `guide file ${file}.md not found` : found.has(anchor) ? "" : `no heading '#${anchor}' in ${file}.md`;
        if (why) add("ANCHOR_UNKNOWN", loc === cfg.baseLocale ? "error" : "warn", cfg.locales[loc], `'${path}.guide_anchor': ${why}`, lineOf[loc]?.get(`${path}.guide_anchor`));
      }
    }
  }

  // Glossary rules (per locale).
  const glossaryRules = cfg.glossary ? loadGlossaryRules(join(root, cfg.glossary.file)) : undefined;
  if (glossaryRules && cfg.glossary) {
    for (const [loc, map] of Object.entries(flat)) {
      const file = cfg.locales[loc];
      for (const v of checkGlossary(loc, map, glossaryRules)) {
        const pref = v.rule.preferred ? ` (use '${v.rule.preferred}')` : "";
        const id = v.rule.id ? ` [${v.rule.id}]` : "";
        add("GLOSSARY_VIOLATION", cfg.glossary.enforce, file, `'${v.key}': forbidden term '${v.match}'${pref}${id}`, lineOf[loc]?.get(v.key));
      }
    }
  }

  // IPC ErrorCode -> common.error.* contract (per locale).
  const errorCodes = cfg.errorCodesContract ? loadErrorCodes(join(root, cfg.errorCodesContract.file)) : undefined;
  if (errorCodes && cfg.errorCodesContract) {
    for (const [loc, map] of Object.entries(flat)) {
      const file = cfg.locales[loc];
      for (const v of checkErrorKeys(loc, map, errorCodes)) {
        const msg =
          v.reason === "invalid_key"
            ? `ErrorCode '${v.code}' has invalid messageKey '${v.messageKey}' (expected common.error.*)`
            : `ErrorCode '${v.code}' requires key '${v.messageKey}' in ${loc}`;
        add("ERROR_KEY_MISSING", cfg.errorCodesContract.enforce, file, msg);
      }
    }
  }

  // SPEC-P02 x-literaw.i18n (per locale) + pending list (path-to-node.md §3).
  if (cfg.paramsI18n && existsSync(join(root, cfg.paramsI18n.schema))) {
    const p = cfg.paramsI18n;
    const leaves = collectParamLeaves(JSON.parse(readFileSync(join(root, p.schema), "utf8")));
    const pending = new Set(parsePendingPaths(readFileSync(join(root, p.pendingDoc), "utf8")));
    for (const i of checkParamKeys(leaves, flat, pending, new Set(p.noControl))) {
      const level = i.code === "PARAM_I18N_MISSING" ? p.enforce : i.code === "PARAM_I18N_PENDING" ? "warn" : "error";
      add(i.code, level, i.locale ? cfg.locales[i.locale] : p.schema, i.message);
    }
  }

  // Source usage & orphan keys.
  const known = new Set(base.keys());
  const toolKeys = new Set(controls(trees[cfg.baseLocale], cfg.control.field).keys());
  const scan = scanOrphans(root, known, toolKeys, cfg.source);
  for (const u of scan.unknown) {
    add("KEY_UNKNOWN", "error", u.file, `key '${u.ref}' is not defined in ${cfg.locales[cfg.baseLocale]}`);
  }
  for (const k of scan.orphans) {
    add("KEY_UNUSED", cfg.source.unusedKeys, cfg.locales[cfg.baseLocale], `key '${k}' is not used in ui/src`, lineOf[cfg.baseLocale]?.get(k));
  }

  // SPEC-F05 REQ-F05-10: Vietnamese diacritics in source files (--scan-source).
  if (opts.scanSource) {
    const level = cfg.sourceDiacritic?.enforce ?? "error";
    for (const f of scanSourceDiacritics(root, cfg.sourceDiacritic)) {
      add("SRC_DIACRITIC", level, f.file, `Vietnamese diacritic '${f.match}' in source file: ${f.snippet}`, f.line);
    }
  }
  return diags;
}
