import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseFrontMatter, type FrontMatter } from "./frontmatter.ts";
import { extractSearchDocs, serializeSearchIndex, type IndexDoc } from "./index.ts";
import { checkAllowlist } from "./render/allowlist.ts";
import { renderPage, type Issue, type Section } from "./render/markdown.ts";

export const GUIDE_SRC = fileURLToPath(new URL("../../../docs/05-ux/user-guide", import.meta.url));
export const GUIDE_OUT = fileURLToPath(new URL("../../../ui/public/guide", import.meta.url));

export interface Diagnostic extends Issue {
  /** relative to the guide source directory */
  file: string;
}

/** Matches `GuidePageMeta` in contracts/guide_types.ts. */
interface PageMeta extends FrontMatter {
  file: string;
  fallbackFrom?: "vi";
  sections: Section[];
  htmlBytes: number;
}

const list = (dir: string, ext: string): string[] =>
  existsSync(dir) ? readdirSync(dir).filter((f) => f.endsWith(ext)).sort() : [];

/** Writes toc.json, pages/*.html, media and recipes. Throws if rendered HTML leaves the allowlist. */
export function buildGuide({ srcDir = GUIDE_SRC, outDir = GUIDE_OUT } = {}): { diagnostics: Diagnostic[] } {
  const diagnostics: Diagnostic[] = [];
  const mediaDir = join(srcDir, "media");
  rmSync(outDir, { recursive: true, force: true });

  const assets = createHash("sha256");
  for (const [sub, ext] of [["media", ".webp"], ["recipes", ".json"]]) {
    for (const name of list(join(srcDir, sub), ext)) {
      mkdirSync(join(outDir, sub), { recursive: true });
      cpSync(join(srcDir, sub, name), join(outDir, sub, name));
      assets.update(name).update(readFileSync(join(srcDir, sub, name)));
    }
  }
  const assetHash = assets.digest("hex");

  let viPages: PageMeta[] = [];
  for (const locale of ["vi", "en"] as const) {
    const pagesDir = join(outDir, locale, "pages");
    mkdirSync(pagesDir, { recursive: true });
    const hash = createHash("sha256").update(assetHash);
    const searchDocs: IndexDoc[] = [];
    const pages: PageMeta[] = list(join(srcDir, locale), ".md").map((name) => {
      const file = name.slice(0, -3);
      const path = `${locale}/${name}`;
      const fm = parseFrontMatter(readFileSync(join(srcDir, locale, name), "utf8"), file);
      for (const message of fm.errors) diagnostics.push({ code: "GUIDE-FM", file: path, line: 1, message });
      const { html, sections, issues } = renderPage(fm.body, mediaDir);
      for (const i of issues) diagnostics.push({ ...i, file: path, line: i.line + fm.bodyLine });
      const bad = checkAllowlist(html);
      if (bad.length) throw new Error(`${path}: HTML ngoài allowlist: ${bad.join(" ")}`);
      writeFileSync(join(pagesDir, `${file}.html`), html);
      hash.update(file).update(html);
      searchDocs.push(...extractSearchDocs(fm.body, { file, title: fm.meta.title, keywords: fm.meta.keywords }));
      return { file, ...fm.meta, sections, htmlBytes: Buffer.byteLength(html) };
    });
    const searchIndexJson = serializeSearchIndex(searchDocs, locale);
    writeFileSync(join(outDir, locale, "search-index.json"), searchIndexJson);
    hash.update(searchIndexJson);
    if (locale === "vi") viPages = pages;
    else {
      const own = new Set(pages.map((p) => p.file));
      pages.push(...viPages.filter((p) => !own.has(p.file)).map((p) => ({ ...p, fallbackFrom: "vi" as const })));
    }
    pages.sort((a, b) => a.order - b.order || (a.file < b.file ? -1 : 1));
    const buildHash = hash.update(JSON.stringify(pages)).digest("hex").slice(0, 16);
    writeFileSync(join(outDir, locale, "toc.json"), JSON.stringify({ locale, buildHash, pages }));
  }
  return { diagnostics };
}
