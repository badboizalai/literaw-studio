// I18N-ANCHOR (SPEC-F05 REQ-F05-05): `guide_anchor` = "<file>#<anchor>" must hit a heading in the vi guide.
// Explicit `{#id}` wins; otherwise the heading text is slugified (diacritics stripped).
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

export function slugify(h: string): string {
  return h
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/đ/g, "d")
    .replace(/Đ/g, "D")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
}

/** Anchors of a guide file, or undefined if the file does not exist. */
export function guideAnchors(dir: string, file: string): Set<string> | undefined {
  const p = join(dir, `${file}.md`);
  if (!existsSync(p)) return undefined;
  const out = new Set<string>();
  let fence = false;
  for (const line of readFileSync(p, "utf8").split(/\r?\n/)) {
    if (/^\s*(```|~~~)/.test(line)) fence = !fence;
    const m = !fence && /^#{1,6}\s+(.*?)\s*#*\s*$/.exec(line);
    if (!m) continue;
    const ex = /\{#([A-Za-z0-9_-]+)\}\s*$/.exec(m[1]);
    if (ex) out.add(ex[1]);
    else out.add(slugify(m[1]));
  }
  return out;
}
