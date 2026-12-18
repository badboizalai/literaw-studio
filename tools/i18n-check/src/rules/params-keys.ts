// SPEC-P02 REQ-P02-02 / AC-P02-02 (T-P02-03): every x-literaw.i18n of params.schema.json must exist in every locale;
// a null i18n is allowed only for paths listed in contracts/path-to-node.md §3 (pending list) or marked noControl.

export interface ParamLeaf {
  /** Schema path with `/properties` segments removed, e.g. `/wb/mode` or `/$defs/grading_wheel/h`. */
  path: string;
  i18n: string | null;
}

export interface ParamKeyIssue {
  code: "PARAM_I18N_MISSING" | "PARAM_I18N_PENDING" | "PARAM_I18N_UNLISTED";
  path: string;
  /** Set for PARAM_I18N_MISSING: the locale lacking the key. */
  locale?: string;
  message: string;
}

/** Collect every schema node that carries `x-literaw.i18n` (null or a key). */
export function collectParamLeaves(schema: unknown, path = "", out: ParamLeaf[] = []): ParamLeaf[] {
  if (schema === null || typeof schema !== "object") return out;
  const rec = schema as Record<string, unknown>;
  const xl = rec["x-literaw"] as { i18n?: string | null } | undefined;
  if (xl && "i18n" in xl) {
    out.push({ path: path.split("/").filter((s) => s !== "properties").join("/"), i18n: xl.i18n ?? null });
  }
  for (const [k, v] of Object.entries(rec)) {
    if (k !== "x-literaw" && k !== "default") collectParamLeaves(v, `${path}/${k}`, out);
  }
  return out;
}

/** Expand `{a,b}` groups: `/x/{a,b}/y` -> [`/x/a/y`, `/x/b/y`]. */
export function expandBraces(path: string): string[] {
  const m = /\{([^}]+)\}/.exec(path);
  if (!m) return [path];
  const pre = path.slice(0, m.index);
  const post = path.slice(m.index + m[0].length);
  return m[1].split(",").flatMap((alt) => expandBraces(pre + alt.trim() + post));
}

/** Paths in the `## 3.` table of path-to-node.md (pending i18n keys); table rows start with `| \`/path\``. */
export function parsePendingPaths(markdown: string): string[] {
  const lines = markdown.split("\n");
  const start = lines.findIndex((l) => l.startsWith("## 3."));
  if (start < 0) return [];
  const out: string[] = [];
  for (const line of lines.slice(start + 1)) {
    if (line.startsWith("## ")) break;
    const m = /^\|\s*`(\/[^`]+)`/.exec(line);
    if (m) out.push(...expandBraces(m[1]));
  }
  return out;
}

/** Check leaves against flattened locale maps (locale -> dotted key -> value). */
export function checkParamKeys(
  leaves: ParamLeaf[],
  locales: Record<string, Map<string, string>>,
  pending: Set<string>,
  noControl: Set<string>,
): ParamKeyIssue[] {
  const out: ParamKeyIssue[] = [];
  for (const leaf of leaves) {
    if (leaf.i18n !== null) {
      for (const [loc, map] of Object.entries(locales)) {
        if (!map.get(leaf.i18n)?.trim()) {
          out.push({
            code: "PARAM_I18N_MISSING",
            path: leaf.path,
            locale: loc,
            message: `'${leaf.path}': key '${leaf.i18n}' missing in ${loc}`,
          });
        }
      }
    } else if (noControl.has(leaf.path)) {
      continue;
    } else if (pending.has(leaf.path)) {
      out.push({ code: "PARAM_I18N_PENDING", path: leaf.path, message: `'${leaf.path}': i18n key still pending (path-to-node.md §3)` });
    } else {
      out.push({
        code: "PARAM_I18N_UNLISTED",
        path: leaf.path,
        message: `'${leaf.path}': i18n is null but path is not in path-to-node.md §3 (add a key or list it as noControl)`,
      });
    }
  }
  return out;
}
