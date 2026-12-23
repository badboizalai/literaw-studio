// HELP-ANCHOR-SEMANTIC (SPEC-U05 REQ-U05-11): the control label appears where its guide_anchor points.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Diagnostic } from "../../check.ts";
import { slugify } from "../anchor.ts";
import { diag, toolLeaves, type LocaleDoc } from "./uiKey.ts";

// Matched before diacritics are folded: folded "do"/"da" would also drop "độ"/"da" (skin).
const STOP = new Set("và của cho các một the a an of and to".split(" "));

/** " w1 w2 " without stop words or diacritics, so `includes` matches whole words. */
function fold(s: string): string {
  const words = s.normalize("NFC").toLowerCase().split(/[^\p{L}\p{N}]+/u).filter((w) => w && !STOP.has(w));
  return ` ${slugify(words.join(" ")).replaceAll("-", " ")} `;
}

/** Heading title + first 300 characters of the section + front-matter keywords, or undefined if not found. */
function target(dir: string, file: string, anchor: string): string[] | undefined {
  const p = join(dir, `${file}.md`);
  if (!existsSync(p)) return undefined;
  const text = readFileSync(p, "utf8").replace(/\r\n/g, "\n");
  const keywords = /^---\n[\s\S]*?^keywords:\s*\[(.*?)\][\s\S]*?^---$/m.exec(text)?.[1] ?? "";
  const lines = text.split("\n");
  const heading = (l: string) => /^(#{1,6})\s+(.*?)\s*#*\s*$/.exec(l);
  for (let i = 0; i < lines.length; i++) {
    const m = heading(lines[i]);
    if (!m) continue;
    const id = /\{#([A-Za-z0-9_-]+)\}\s*$/.exec(m[2]);
    if ((id ? id[1] : slugify(m[2])) !== anchor) continue;
    let end = i + 1;
    while (end < lines.length && (heading(lines[end])?.[1].length ?? 7) > m[1].length) end++;
    const body = lines.slice(i + 1, end).join("\n").trim();
    return [m[2].replace(/\{#.*\}\s*$/, ""), [...body].slice(0, 300).join(""), ...keywords.split(",")];
  }
  return undefined;
}

/** `reviewed` is locales/_help_anchor_reviewed.json: key -> review note. */
export function helpAnchorSemantic(vi: LocaleDoc, guideDir: string, reviewed: Record<string, string>): Diagnostic[] {
  const out: Diagnostic[] = [];
  for (const [key, node] of toolLeaves(vi.tree)) {
    const { label, guide_anchor: ga } = node;
    if (Object.hasOwn(reviewed, key) || typeof label !== "string" || typeof ga !== "string") continue;
    const [file, anchor] = ga.split("#");
    const parts = target(guideDir, file, anchor);
    if (!parts) continue; // broken anchors are I18N-ANCHOR / HELP-ANCHOR-FORMAT
    const want = fold(label);
    if (parts.some((t) => fold(t).includes(want))) continue;
    out.push(diag("HELP-ANCHOR-SEMANTIC", "warn", vi, `${key}.guide_anchor`, `'${label}' not found at ${ga}`));
  }
  return out;
}
