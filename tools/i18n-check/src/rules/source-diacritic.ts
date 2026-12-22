// SRC-DIACRITIC (SPEC-F05 REQ-F05-10): scan .rs/.ts/.svelte source files for Vietnamese diacritics.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { extname, join, relative } from "node:path";

export interface SourceDiacriticConfig {
  extensions?: string[];
  ignore?: string[];
  enforce?: "warn" | "error";
}

export interface DiacriticFinding {
  file: string;
  line: number;
  column: number;
  match: string;
  snippet: string;
}

// All Vietnamese letters with diacritics (Latin-1, Latin Extended-A/B, Latin Extended Additional U+1EA0..U+1EF9).
// Written with \u escapes so this file itself contains no literal Vietnamese characters.
export const VI_DIACRITIC_RE =
  /[\u00C0-\u00C3\u00C8-\u00CA\u00CC\u00CD\u00D2-\u00D5\u00D9\u00DA\u00DD\u00E0-\u00E3\u00E8-\u00EA\u00EC\u00ED\u00F2-\u00F5\u00F9\u00FA\u00FD\u0102\u0103\u0110\u0111\u0128\u0129\u0168\u0169\u01A0\u01A1\u01AF\u01B0\u1EA0-\u1EF9]/;

export const DEFAULT_EXTENSIONS = [".rs", ".ts", ".svelte"];

export const DEFAULT_IGNORE = [
  "locales/**",
  "docs/**",
  "specs/**",
  "**/fixtures/**",
  "**/tests/**",
  "**/*.test.*",
  "**/*.spec.*",
  "**/*.stories.*",
];

const SKIP_DIRS = new Set(["node_modules", ".git", "target", "dist", ".svelte-kit", "build", ".i18n-build"]);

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
    if (SKIP_DIRS.has(name)) continue;
    const p = join(dir, name);
    const st = statSync(p);
    if (st.isDirectory()) walk(p, out);
    else if (st.isFile()) out.push(p);
  }
  return out;
}

export function scanSourceDiacritics(root: string, cfg: SourceDiacriticConfig = {}): DiacriticFinding[] {
  const exts = new Set(cfg.extensions ?? DEFAULT_EXTENSIONS);
  const ignore = (cfg.ignore ?? DEFAULT_IGNORE).map(globToRegex);
  const files = walk(root)
    .map((abs) => ({ abs, rel: relative(root, abs).replaceAll("\\", "/") }))
    .filter(({ rel }) => exts.has(extname(rel)) && !ignore.some((re) => re.test(rel)))
    .sort((a, b) => a.rel.localeCompare(b.rel));

  const findings: DiacriticFinding[] = [];
  for (const { abs, rel } of files) {
    const lines = readFileSync(abs, "utf8").split(/\r?\n/);
    for (let i = 0; i < lines.length; i++) {
      const nfc = lines[i].normalize("NFC");
      const m = VI_DIACRITIC_RE.exec(nfc);
      if (m) {
        findings.push({
          file: rel,
          line: i + 1,
          column: m.index + 1,
          match: m[0],
          snippet: lines[i].trim().slice(0, 60),
        });
      }
    }
  }
  return findings;
}
