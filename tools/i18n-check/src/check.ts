// i18n-check core (SPEC-F00 REQ-F00-12). No runtime dependencies.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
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
  source: { globs: string[]; ignore: string[]; usagePatterns: string[]; unusedKeys: "warn" | "error" };
  unicode: { requireNFC: boolean };
  /** SPEC-F05 I18N-SCHEMA/META level; "warn" until T-F05-05 fixes existing locale data. */
  schema?: { enforce: "warn" | "error"; metaFile: string };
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

function placeholders(s: string, re: RegExp): string[] {
  return [...s.matchAll(re)].map((m) => m[1]).sort();
}

function globToRegex(glob: string): RegExp {
  let re = "^";
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i];
    if (c === "*" && glob[i + 1] === "*") {
      if (glob[i + 2] === "/") {
        re += "(?:.*/)?";
        i += 2;
      } else {
        re += ".*";
        i += 1;
      }
    } else if (c === "*") re += "[^/]*";
    else re += c.replace(/[.+^${}()|[\]\\?]/g, "\\$&");
  }
  return new RegExp(re + "$");
}

function walk(dir: string, out: string[] = []): string[] {
  if (!existsSync(dir)) return out;
  for (const name of readdirSync(dir)) {
    if (name === "node_modules" || name === ".git" || name === "dist") continue;
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, out);
    else out.push(p);
  }
  return out;
}

export function check(root: string, cfg: Config): Diagnostic[] {
  const diags: Diagnostic[] = [];
  const add = (code: string, level: "error" | "warn", file: string, message: string, line?: number) =>
    diags.push({ code, level, file, message, ...(line ? { line } : {}) });
  const keyRe = new RegExp(cfg.keyPattern);
  const phRe = new RegExp(cfg.placeholderPattern, "g");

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
      const a = placeholders(bv, phRe).join(",");
      const b = placeholders(v, phRe).join(",");
      if (a !== b) add("PLACEHOLDER_MISMATCH", "error", file, `'${k}': {${a}} in ${cfg.baseLocale} vs {${b}} in ${loc}`);
    }
  }

  // Tooltip field set (per locale).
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
        if (typeof v === "string" && [...v].length > lim.maxChars) {
          add("TOOLTIP_TOO_LONG", "error", cfg.locales[loc], `'${path}.${f}' has ${[...v].length} chars (max ${lim.maxChars})`);
        }
      }
    }
  }

  // Source usage.
  const globs = cfg.source.globs.map(globToRegex);
  const ignore = cfg.source.ignore.map(globToRegex);
  const used = new Set<string>();
  const known = new Set(base.keys());
  const underscored = new Map([...known].map((k) => [k.replaceAll(".", "_"), k]));
  const patterns = cfg.source.usagePatterns.map((p) => new RegExp(p, "g"));
  for (const f of walk(join(root, "ui"))) {
    const rel = relative(root, f).replaceAll("\\", "/");
    if (!globs.some((g) => g.test(rel)) || ignore.some((g) => g.test(rel))) continue;
    const text = readFileSync(f, "utf8");
    for (const re of patterns) {
      for (const m of text.matchAll(re)) {
        const ref = m[1];
        const resolved = known.has(ref) ? ref : underscored.get(ref);
        if (resolved) used.add(resolved);
        else add("KEY_UNKNOWN", "error", rel, `key '${ref}' is not defined in ${cfg.locales[cfg.baseLocale]}`);
      }
    }
  }
  for (const k of known) {
    if (!used.has(k)) add("KEY_UNUSED", cfg.source.unusedKeys, cfg.locales[cfg.baseLocale], `key '${k}' is not used in ui/src`);
  }
  return diags;
}
