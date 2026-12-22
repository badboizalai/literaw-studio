// I18N-ORPHAN (SPEC-F05 REQ-F05-24): scan ui/src/** for key references and report unused keys.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";

export interface SourceConfig {
  globs: string[];
  ignore: string[];
  usagePatterns: string[];
  unusedKeys: "warn" | "error";
}

export interface OrphanScanResult {
  used: Set<string>;
  orphans: string[];
  unknown: Array<{ file: string; ref: string }>;
}

const LITERAL_KEY_RE =
  /['"]((?:view|edit|retouch|effects|preset|context|library|batch|export|common)\.[a-z0-9_.]+)['"]/g;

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
    // .i18n-build is generated output that vitest rewrites in parallel; scanning it races (ENOENT)
    if (name === "node_modules" || name === ".git" || name === "dist" || name === ".i18n-build") continue;
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, out);
    else out.push(p);
  }
  return out;
}

export function scanOrphans(
  root: string,
  known: Set<string>,
  toolKeys: Set<string>,
  source: SourceConfig,
): OrphanScanResult {
  const globs = source.globs.map(globToRegex);
  const ignore = source.ignore.map(globToRegex);
  const used = new Set<string>();
  const unknown: Array<{ file: string; ref: string }> = [];
  const underscored = new Map([...known].map((k) => [k.replaceAll(".", "_"), k]));
  const toolChildren = new Map<string, string[]>();
  for (const tk of toolKeys) {
    const prefix = `${tk}.`;
    const children: string[] = [];
    for (const k of known) {
      if (k.startsWith(prefix)) children.push(k);
    }
    toolChildren.set(tk, children);
  }

  const markUsed = (ref: string): boolean => {
    const direct = known.has(ref) ? ref : underscored.get(ref);
    if (direct) {
      used.add(direct);
      return true;
    }
    const children = toolChildren.get(ref);
    if (children) {
      for (const c of children) used.add(c);
      return true;
    }
    return false;
  };

  const patterns = source.usagePatterns.map((p) => new RegExp(p, "g"));
  for (const f of walk(join(root, "ui"))) {
    const rel = relative(root, f).replaceAll("\\", "/");
    if (!globs.some((g) => g.test(rel)) || ignore.some((g) => g.test(rel))) continue;
    const text = readFileSync(f, "utf8");
    for (const re of patterns) {
      for (const m of text.matchAll(re)) {
        if (!markUsed(m[1])) unknown.push({ file: rel, ref: m[1] });
      }
    }
    for (const m of text.matchAll(LITERAL_KEY_RE)) {
      markUsed(m[1]);
    }
  }

  const orphans: string[] = [];
  for (const k of known) {
    if (!used.has(k)) orphans.push(k);
  }
  return { used, orphans, unknown };
}
