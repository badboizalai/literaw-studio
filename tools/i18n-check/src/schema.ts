// I18N-SCHEMA / I18N-META / I18N-EMPTY (SPEC-F05 REQ-F05-04/-08/-21). Hand-checks the structure of
// schema/locale.schema.json and schema/locale-meta.schema.json; no validator dependency.
// shortcut: schema file is the contract, not read at runtime; keep constants below in sync, upgrade to ajv if the schema grows.

const SEGMENT = /^[a-z][a-z0-9_]*$/;
const ANCHOR = /^[0-9]{2}-[a-z0-9-]+#[a-z0-9-]+$/;
const MODULES = ["view", "edit", "retouch", "effects", "preset", "context", "library", "batch", "export", "common"];
const LEAF_FIELDS = ["label", "tooltip_short", "tooltip_long", "guide_anchor", "unit", "placeholder", "disabled_reason"];
const LEAF_REQUIRED = ["label", "tooltip_short", "tooltip_long", "guide_anchor"];
const BAD_VALUES = new Set(["@todo", "???", "TODO"]);
const META_KEY = /^[a-z]{2}(-[A-Z]{2}|-[A-Z][a-z]{3}|-XA)?$/;
const META_FIELDS = ["name", "dir", "intl", "release", "fallback", "font_stack", "pseudo"];

export interface Issue {
  path: string;
  message: string;
}

const isObj = (v: unknown): v is Record<string, unknown> => v !== null && typeof v === "object" && !Array.isArray(v);

/** Returns a message if the string is not an acceptable translation value. */
export function emptyReason(v: string): string | undefined {
  if (v.trim() === "") return "empty or whitespace-only";
  if (BAD_VALUES.has(v.trim())) return `placeholder value '${v.trim()}'`;
  return undefined;
}

function leaf(node: Record<string, unknown>, path: string, out: Issue[]) {
  for (const f of LEAF_REQUIRED) if (!(f in node)) out.push({ path, message: `tool-leaf lacks '${f}'` });
  for (const [k, v] of Object.entries(node)) {
    if (!LEAF_FIELDS.includes(k)) out.push({ path: `${path}.${k}`, message: `unknown tool-leaf field '${k}'` });
    else if (typeof v !== "string") out.push({ path: `${path}.${k}`, message: "must be a string" });
    else if (k === "guide_anchor" && !ANCHOR.test(v)) out.push({ path: `${path}.${k}`, message: `'${v}' does not match NN-slug#anchor` });
  }
}

const isLeafLike = (o: Record<string, unknown>) => ["tooltip_short", "tooltip_long", "guide_anchor"].some((f) => f in o);

/** `common`: strings, tool-leaves, or groups (up to 2 extra levels). */
function common(node: unknown, path: string, depth: number, out: Issue[]) {
  if (typeof node === "string") return;
  if (!isObj(node)) return void out.push({ path, message: "must be a string or object" });
  if (isLeafLike(node)) return leaf(node, path, out);
  for (const [k, v] of Object.entries(node)) {
    if (!SEGMENT.test(k)) out.push({ path: `${path}.${k}`, message: `segment '${k}' must match ${SEGMENT}` });
    if (depth >= 2 && typeof v !== "string" && !(isObj(v) && isLeafLike(v))) out.push({ path: `${path}.${k}`, message: "common nested too deep" });
    else common(v, `${path}.${k}`, depth + 1, out);
  }
}

export function validateLocale(tree: unknown): Issue[] {
  const out: Issue[] = [];
  if (!isObj(tree)) return [{ path: "", message: "root must be an object" }];
  if (!("common" in tree)) out.push({ path: "", message: "missing required module 'common'" });
  for (const [mod, node] of Object.entries(tree)) {
    if (!MODULES.includes(mod)) out.push({ path: mod, message: `unknown module '${mod}'` });
    else if (mod === "common") common(node, mod, 0, out) ;
    else if (!isObj(node)) out.push({ path: mod, message: "module must be an object" });
    else {
      for (const [tool, leaves] of Object.entries(node)) {
        if (!SEGMENT.test(tool)) out.push({ path: `${mod}.${tool}`, message: `segment '${tool}' must match ${SEGMENT}` });
        if (!isObj(leaves)) { out.push({ path: `${mod}.${tool}`, message: "tool must be an object of tool-leaves" }); continue; }
        for (const [field, l] of Object.entries(leaves)) {
          const p = `${mod}.${tool}.${field}`;
          if (!SEGMENT.test(field)) out.push({ path: p, message: `segment '${field}' must match ${SEGMENT}` });
          if (isObj(l)) leaf(l, p, out);
          else out.push({ path: p, message: "expected a tool-leaf object {label,tooltip_short,tooltip_long,guide_anchor}" });
        }
      }
    }
  }
  return out;
}

export function validateMeta(meta: unknown, localeIds: string[]): Issue[] {
  const out: Issue[] = [];
  if (!isObj(meta)) return [{ path: "", message: "root must be an object" }];
  for (const r of ["vi", "en"]) if (!(r in meta)) out.push({ path: "", message: `missing required locale '${r}'` });
  for (const id of localeIds) if (!(id in meta)) out.push({ path: id, message: `locale '${id}' has a file but no meta entry` });
  for (const [id, m] of Object.entries(meta)) {
    if (!META_KEY.test(id)) out.push({ path: id, message: "invalid locale id" });
    if (!isObj(m)) { out.push({ path: id, message: "must be an object" }); continue; }
    for (const f of ["name", "dir", "intl", "release", "fallback"]) if (!(f in m)) out.push({ path: `${id}.${f}`, message: "required" });
    for (const k of Object.keys(m)) if (!META_FIELDS.includes(k)) out.push({ path: `${id}.${k}`, message: "unknown field" });
    if ("dir" in m && m.dir !== "ltr" && m.dir !== "rtl") out.push({ path: `${id}.dir`, message: "must be ltr|rtl" });
    if ("release" in m && typeof m.release !== "boolean") out.push({ path: `${id}.release`, message: "must be boolean" });
    if ("fallback" in m && m.fallback !== null && typeof m.fallback !== "string") out.push({ path: `${id}.fallback`, message: "must be string|null" });
  }
  return out;
}

/** Line (1-based) of each dotted path in JSON text; tolerant scanner, only used for diagnostics. */
export function locate(text: string): Map<string, number> {
  const lines = new Map<string, number>();
  let i = 0, line = 1;
  const ws = () => { while (i < text.length && /\s/.test(text[i])) { if (text[i] === "\n") line++; i++; } };
  const str = () => { const s = i++; while (i < text.length && text[i] !== '"') i += text[i] === "\\" ? 2 : 1; i++; return JSON.parse(text.slice(s, i)) as string; };
  const val = (path: string) => {
    ws();
    if (text[i] === "{") {
      i++;
      for (ws(); text[i] === '"'; ws()) {
        const at = line, k = str(); ws(); i++;
        const p = path ? `${path}.${k}` : k;
        lines.set(p, at);
        val(p); ws();
        if (text[i] === ",") { i++; ws(); }
      }
      i++;
    } else if (text[i] === "[") {
      i++; for (ws(); text[i] !== "]" && i < text.length; ws()) { val(path); ws(); if (text[i] === ",") i++; } i++;
    } else if (text[i] === '"') str();
    else while (i < text.length && !/[,}\]\s]/.test(text[i])) i++;
  };
  try { val(""); } catch { /* shortcut: partial map on malformed input, JSON_INVALID is reported separately */ }
  return lines;
}
