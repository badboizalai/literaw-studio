import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import MarkdownIt from "markdown-it";
import { GUIDE_OUT, GUIDE_SRC } from "../build.ts";
import { parseFrontMatter } from "../frontmatter.ts";
import { renderPage, type Section } from "../render/markdown.ts";

import { renderShortcuts } from "../render/shortcuts.ts";
import { renderTry } from "../render/try.ts";
import { lintModuleAnchors } from "./moduleAnchor.ts";
import { lintRecipes } from "./recipe.ts";
import { lintShortcutScope } from "./shortcuts.ts";
import { lintTry } from "./try.ts";

export const LOCALES_DIR = fileURLToPath(new URL("../../../../locales", import.meta.url));

const FILE_NAME_RE = /^\d{2}-[a-z0-9-]+\.md$/;
const ALLOWED_FM_KEYS = new Set(["title", "order", "keywords", "locale_status"]);
const MAX_IMG_BYTES = 200 * 1024;
const DEFAULT_MAX_INDEX_BYTES = 1024 * 1024;
const DEFAULT_MAX_TOTAL_BYTES = 15 * 1024 * 1024;
const MIN_VI_ARTICLES = 40;
const MIN_TOOLTIP_CHARS = 200;
const MIN_TOOLTIP_RATIO = 0.9;

export type LintLevel = "error" | "warn";
export type LintCode =
  | "GUIDE-MODULE-ANCHOR"
  | "GUIDE-FM"
  | "GUIDE-ANCHOR-MISSING"
  | "GUIDE-ANCHOR-DUP"
  | "GUIDE-LINK"
  | "GUIDE-LINK-EXTERNAL"
  | "GUIDE-RAW-HTML"
  | "GUIDE-IMG"
  | "GUIDE-TRY"
  | "GUIDE-RECIPE"
  | "GUIDE-SHORTCUT-SCOPE"
  | "GUIDE-PARITY"
  | "GUIDE-COUNT"
  | "GUIDE-TOOLTIP-DEPTH"
  | "GUIDE-SIZE";

export interface LintDiagnostic {
  code: LintCode;
  level: LintLevel;
  file: string;
  line: number;
  message: string;
}

export interface LintOptions {
  srcDir?: string;
  outDir?: string;
  localesDir?: string;
  sprint?: string;
  maxSearchIndexBytes?: number;
  maxTotalBytes?: number;
}

export interface GuideMetrics {
  viArticles: number;
  tooltipDepth: {
    total: number;
    deep: number;
    ratio: number;
    shallow: Array<{ key: string; anchor: string; chars: number }>;
  };
  parity: {
    viFiles: number;
    enFiles: number;
    missingFiles: string[];
    extraEnFiles: string[];
    missingAnchors: Record<string, string[]>;
    viAnchors: number;
    enMatchedAnchors: number;
  };
  sizes: {
    totalBytes: number;
    maxTotalBytes: number;
    searchIndexBytes: { vi: number; en: number };
    maxSearchIndexBytes: number;
  };
}

export interface LintResult {
  diagnostics: LintDiagnostic[];
  metrics: GuideMetrics;
  sprint: string;
  hasErrors: boolean;
}

interface InternalLink {
  raw: string;
  targetFile: string | null;
  targetAnchor: string | null;
  line: number;
}

interface ParsedPage {
  file: string;
  name: string;
  relPath: string;
  anchors: Set<string>;
  sections: Section[];
  links: InternalLink[];
  htmlBytes: number;
}

const probe = new MarkdownIt("commonmark", { html: false, linkify: false, typographer: false }).enable("table");
renderTry(probe);
renderShortcuts(probe);
type Token = ReturnType<typeof probe.parse>[number];

const listFiles = (dir: string, ext: string): string[] =>
  existsSync(dir) ? readdirSync(dir).filter((f) => f.endsWith(ext)).sort() : [];

function isS8OrLater(sprint: string): boolean {
  const m = /^S(\d+)$/i.exec(sprint.trim());
  return m ? Number(m[1]) >= 8 : false;
}

function parseInternalHref(raw: string): { targetFile: string | null; targetAnchor: string | null } | null {
  if (/^#[a-z0-9-]+$/.test(raw)) return { targetFile: null, targetAnchor: raw.slice(1) };
  const guide = /^guide:(?:\/\/)?([a-z0-9-]+)(?:#([a-z0-9-]+))?$/.exec(raw);
  if (guide) return { targetFile: guide[1], targetAnchor: guide[2] ?? null };
  const md = /^(\d{2}-[a-z0-9-]+)\.md(?:#([a-z0-9-]+))?$/.exec(raw);
  if (md) return { targetFile: md[1], targetAnchor: md[2] ?? null };
  return null;
}

function inspectFrontMatter(
  source: string,
  relPath: string,
  fileName: string,
  seenOrders: Map<number, string>,
  diagnostics: LintDiagnostic[],
): ReturnType<typeof parseFrontMatter> {
  if (!FILE_NAME_RE.test(fileName)) {
    diagnostics.push({ code: "GUIDE-FM", level: "error", file: relPath, line: 1, message: `tên tệp không khớp ^\\d{2}-[a-z0-9-]+\\.md$: ${fileName}` });
  }
  const fm = parseFrontMatter(source, fileName.slice(0, -3));
  for (const message of fm.errors) {
    diagnostics.push({ code: "GUIDE-FM", level: "error", file: relPath, line: 1, message });
  }

  const text = source.replace(/^\uFEFF/, "").replace(/\r\n/g, "\n");
  const match = /^---\n([\s\S]*?)\n---(?:\n|$)/.exec(text);
  if (match) {
    const raw: Record<string, string> = {};
    const lines = match[1].split("\n");
    for (let i = 0; i < lines.length; i++) {
      const kv = /^([a-z_]+):\s*(.*?)\s*$/.exec(lines[i]);
      if (!kv) continue;
      const [, key, val] = kv;
      raw[key] = val;
      if (!ALLOWED_FM_KEYS.has(key)) {
        diagnostics.push({ code: "GUIDE-FM", level: "error", file: relPath, line: i + 2, message: `thuộc tính front-matter không hợp lệ: ${key}` });
      }
    }
    if (raw.title && raw.title.length > 60) {
      diagnostics.push({ code: "GUIDE-FM", level: "error", file: relPath, line: 1, message: `title vượt quá 60 ký tự (${raw.title.length})` });
    }
    if (fm.meta.keywords.length > 30) {
      diagnostics.push({ code: "GUIDE-FM", level: "error", file: relPath, line: 1, message: `keywords vượt quá 30 mục (${fm.meta.keywords.length})` });
    }
    if (fm.meta.keywords.some((k) => k.length < 2)) {
      diagnostics.push({ code: "GUIDE-FM", level: "error", file: relPath, line: 1, message: "keywords có mục ngắn hơn 2 ký tự" });
    }
    if (/^\d{1,2}$/.test(raw.order ?? "")) {
      const order = Number(raw.order);
      const prev = seenOrders.get(order);
      if (prev) {
        diagnostics.push({ code: "GUIDE-FM", level: "error", file: relPath, line: 1, message: `order ${order} trùng với ${prev}` });
      } else {
        seenOrders.set(order, relPath);
      }
    }
  }
  return fm;
}

function scanBodyTokens(
  body: string,
  bodyLine: number,
  relPath: string,
  mediaDir: string,
  diagnostics: LintDiagnostic[],
): { anchors: Set<string>; links: InternalLink[] } {
  const tokens = probe.parse(body, {});
  const anchors = new Set<string>();
  const links: InternalLink[] = [];
  let line = 1;

  for (let i = 0; i < tokens.length; i++) {
    const token: Token = tokens[i];
    if (token.map) line = token.map[0] + 1;
    const srcLine = line + bodyLine;

    if (token.type === "heading_open") {
      const inline = tokens[i + 1];
      const last = inline?.children?.findLast((c) => c.type !== "text" || c.content !== "");
      const m = last?.type === "text" ? /\s*\{#([a-z0-9-]+)\}$/.exec(last.content) : null;
      if (m) {
        const id = m[1];
        if (anchors.has(id)) {
          diagnostics.push({ code: "GUIDE-ANCHOR-DUP", level: "error", file: relPath, line: srcLine, message: `anchor trùng trong tệp: #${id}` });
        } else {
          anchors.add(id);
        }
      }
    } else if (token.type === "guide_shortcuts") {
      const message = lintShortcutScope(token.content);
      if (message) {
        diagnostics.push({
          code: "GUIDE-SHORTCUT-SCOPE",
          level: "error",
          file: relPath,
          line: srcLine,
          message,
        });
      }
    } else if (token.type === "inline") {
      for (const child of token.children ?? []) {
        if (child.type === "guide_try") {
          const message = lintTry(child.content);
          if (message) diagnostics.push({
            code: "GUIDE-TRY", level: "error", file: relPath, line: srcLine + Number(child.meta?.lineOffset), message,
          });
        } else if (child.type === "link_open") {
          const raw = String(child.attrGet("href") ?? "");
          const parsed = parseInternalHref(raw);
          if (parsed) links.push({ raw, ...parsed, line: srcLine });
        } else if (child.type === "image") {
          const src = String(child.attrGet("src") ?? "");
          const name = /^media\/([a-z0-9_-]+\.webp)$/.exec(src)?.[1];
          if (name) {
            const imgPath = join(mediaDir, name);
            if (existsSync(imgPath)) {
              const bytes = statSync(imgPath).size;
              if (bytes > MAX_IMG_BYTES) {
                diagnostics.push({
                  code: "GUIDE-IMG",
                  level: "error",
                  file: relPath,
                  line: srcLine,
                  message: `ảnh vượt quá 200 KB (${bytes} B): ${src}`,
                });
              }
            }
          }
        }
      }
    }
  }
  return { anchors, links };
}

function collectGuideAnchors(tree: unknown, prefix = "", out: Array<{ key: string; anchor: string }> = []) {
  if (tree !== null && typeof tree === "object" && !Array.isArray(tree)) {
    const rec = tree as Record<string, unknown>;
    if (prefix && typeof rec.label === "string" && typeof rec.guide_anchor === "string" && rec.guide_anchor.trim()) {
      out.push({ key: prefix, anchor: rec.guide_anchor.trim() });
    }
    for (const [k, v] of Object.entries(rec)) {
      collectGuideAnchors(v, prefix ? `${prefix}.${k}` : k, out);
    }
  }
  return out;
}

export function lintGuide(opts: LintOptions = {}): LintResult {
  const srcDir = opts.srcDir ?? GUIDE_SRC;
  const outDir = opts.outDir ?? GUIDE_OUT;
  const localesDir = opts.localesDir;
  const sprint = opts.sprint ?? "S6";
  const s8Level: LintLevel = isS8OrLater(sprint) ? "error" : "warn";
  const maxSearchIndexBytes = opts.maxSearchIndexBytes ?? DEFAULT_MAX_INDEX_BYTES;
  const maxTotalBytes = opts.maxTotalBytes ?? DEFAULT_MAX_TOTAL_BYTES;

  const diagnostics: LintDiagnostic[] = [];
  const mediaDir = join(srcDir, "media");
  const pagesByLocale: Record<"vi" | "en", Map<string, ParsedPage>> = { vi: new Map(), en: new Map() };

  for (const locale of ["vi", "en"] as const) {
    const seenOrders = new Map<number, string>();
    for (const name of listFiles(join(srcDir, locale), ".md")) {
      const file = name.slice(0, -3);
      const relPath = `${locale}/${name}`;
      const source = readFileSync(join(srcDir, locale, name), "utf8");
      const fm = inspectFrontMatter(source, relPath, name, seenOrders, diagnostics);
      const { html, sections, issues } = renderPage(fm.body, mediaDir);
      for (const issue of issues) {
        diagnostics.push({ code: issue.code, level: "error", file: relPath, line: issue.line + fm.bodyLine, message: issue.message });
      }
      const { anchors, links } = scanBodyTokens(fm.body, fm.bodyLine, relPath, mediaDir, diagnostics);
      pagesByLocale[locale].set(file, {
        file,
        name,
        relPath,
        anchors,
        sections,
        links,
        htmlBytes: Buffer.byteLength(html),
      });
    }
  }

  if (srcDir === GUIDE_SRC) diagnostics.push(...lintModuleAnchors(pagesByLocale.vi));

  for (const issue of lintRecipes(srcDir, localesDir ?? LOCALES_DIR)) {
    diagnostics.push({ code: "GUIDE-RECIPE", level: "error", ...issue });
  }

  // GUIDE-LINK: verify internal link targets exist (en falls back to vi if target file missing in en).
  for (const locale of ["vi", "en"] as const) {
    for (const page of pagesByLocale[locale].values()) {
      for (const link of page.links) {
        if (link.targetFile === null) {
          if (link.targetAnchor && !page.anchors.has(link.targetAnchor)) {
            diagnostics.push({
              code: "GUIDE-LINK",
              level: "error",
              file: page.relPath,
              line: link.line,
              message: `anchor nội bộ không tồn tại: ${link.raw}`,
            });
          }
          continue;
        }
        const target =
          pagesByLocale[locale].get(link.targetFile) ??
          (locale === "en" ? pagesByLocale.vi.get(link.targetFile) : undefined);
        if (!target) {
          diagnostics.push({
            code: "GUIDE-LINK",
            level: "error",
            file: page.relPath,
            line: link.line,
            message: `tệp đích không tồn tại: ${link.raw}`,
          });
        } else if (link.targetAnchor && !target.anchors.has(link.targetAnchor)) {
          diagnostics.push({
            code: "GUIDE-LINK",
            level: "error",
            file: page.relPath,
            line: link.line,
            message: `anchor đích không tồn tại: ${link.raw}`,
          });
        }
      }
    }
  }

  // GUIDE-PARITY: en files and anchors must match vi.
  const missingFiles: string[] = [];
  const extraEnFiles: string[] = [];
  const missingAnchors: Record<string, string[]> = {};
  let viAnchors = 0;
  let enMatchedAnchors = 0;

  for (const viPage of pagesByLocale.vi.values()) {
    viAnchors += viPage.anchors.size;
    const enPage = pagesByLocale.en.get(viPage.file);
    if (!enPage) {
      missingFiles.push(viPage.name);
      diagnostics.push({
        code: "GUIDE-PARITY",
        level: s8Level,
        file: `en/${viPage.name}`,
        line: 1,
        message: `thiếu bản en tương ứng với vi/${viPage.name}`,
      });
      continue;
    }
    const missing: string[] = [];
    for (const anchor of viPage.anchors) {
      if (enPage.anchors.has(anchor)) {
        enMatchedAnchors++;
      } else {
        missing.push(anchor);
        diagnostics.push({
          code: "GUIDE-PARITY",
          level: s8Level,
          file: enPage.relPath,
          line: 1,
          message: `thiếu anchor #${anchor} so với vi/${viPage.name}`,
        });
      }
    }
    if (missing.length) missingAnchors[viPage.name] = missing;
  }
  for (const enPage of pagesByLocale.en.values()) {
    if (!pagesByLocale.vi.has(enPage.file)) {
      extraEnFiles.push(enPage.name);
      diagnostics.push({
        code: "GUIDE-PARITY",
        level: s8Level,
        file: enPage.relPath,
        line: 1,
        message: `tệp en không khớp tên tệp nào ở vi: ${enPage.name}`,
      });
    }
  }

  // GUIDE-COUNT: >= 40 vi H2 sections with {#id}.
  let viArticles = 0;
  for (const p of pagesByLocale.vi.values()) {
    viArticles += p.sections.filter((s) => s.level === 2).length;
  }
  if (viArticles < MIN_VI_ARTICLES) {
    diagnostics.push({
      code: "GUIDE-COUNT",
      level: s8Level,
      file: "vi",
      line: 1,
      message: `số bài H2 vi có anchor là ${viArticles} (tối thiểu ${MIN_VI_ARTICLES})`,
    });
  }

  // GUIDE-TOOLTIP-DEPTH: >= 90% guide_anchor in locales/vi.json point to sections >= 200 chars.
  const shallow: Array<{ key: string; anchor: string; chars: number }> = [];
  let tooltipTotal = 0;
  let tooltipDeep = 0;
  const viLocalePath = localesDir ? join(localesDir, "vi.json") : undefined;
  if (viLocalePath && existsSync(viLocalePath)) {
    const tree = JSON.parse(readFileSync(viLocalePath, "utf8")) as unknown;
    const refs = collectGuideAnchors(tree);
    tooltipTotal = refs.length;
    for (const { key, anchor } of refs) {
      const [file, id] = anchor.split("#");
      const sec = pagesByLocale.vi.get(file)?.sections.find((s) => s.id === id);
      const chars = sec?.chars ?? 0;
      if (chars >= MIN_TOOLTIP_CHARS) tooltipDeep++;
      else shallow.push({ key, anchor, chars });
    }
    if (tooltipTotal > 0 && tooltipDeep / tooltipTotal < MIN_TOOLTIP_RATIO) {
      diagnostics.push({
        code: "GUIDE-TOOLTIP-DEPTH",
        level: s8Level,
        file: "locales/vi.json",
        line: 1,
        message: `chỉ ${tooltipDeep}/${tooltipTotal} (${((tooltipDeep / tooltipTotal) * 100).toFixed(1)}%) guide_anchor trỏ bài ≥ ${MIN_TOOLTIP_CHARS} ký tự (tối thiểu 90%)`,
      });
    }
  }

  // GUIDE-SIZE: search-index.json <= 1 MB/locale; total guide <= 15 MB.
  const searchIndexBytes = { vi: 0, en: 0 };
  let totalBytes = 0;
  for (const locale of ["vi", "en"] as const) {
    for (const p of pagesByLocale[locale].values()) totalBytes += p.htmlBytes;
    const idxPath = join(outDir, locale, "search-index.json");
    if (existsSync(idxPath)) {
      const bytes = statSync(idxPath).size;
      searchIndexBytes[locale] = bytes;
      totalBytes += bytes;
      if (bytes > maxSearchIndexBytes) {
        diagnostics.push({
          code: "GUIDE-SIZE",
          level: "error",
          file: `${locale}/search-index.json`,
          line: 1,
          message: `search-index.json vượt giới hạn (${bytes} B > ${maxSearchIndexBytes} B)`,
        });
      }
    }
    const tocPath = join(outDir, locale, "toc.json");
    if (existsSync(tocPath)) totalBytes += statSync(tocPath).size;
  }
  for (const [sub, ext] of [["media", ".webp"], ["recipes", ".json"]] as const) {
    for (const name of listFiles(join(srcDir, sub), ext)) {
      totalBytes += statSync(join(srcDir, sub, name)).size;
    }
  }
  if (totalBytes > maxTotalBytes) {
    diagnostics.push({
      code: "GUIDE-SIZE",
      level: "error",
      file: "guide",
      line: 1,
      message: `tổng dung lượng guide vượt giới hạn (${totalBytes} B > ${maxTotalBytes} B)`,
    });
  }

  const hasErrors = diagnostics.some((d) => d.level === "error");
  return {
    diagnostics,
    sprint,
    hasErrors,
    metrics: {
      viArticles,
      tooltipDepth: {
        total: tooltipTotal,
        deep: tooltipDeep,
        ratio: tooltipTotal > 0 ? tooltipDeep / tooltipTotal : 1,
        shallow,
      },
      parity: {
        viFiles: pagesByLocale.vi.size,
        enFiles: pagesByLocale.en.size,
        missingFiles,
        extraEnFiles,
        missingAnchors,
        viAnchors,
        enMatchedAnchors,
      },
      sizes: {
        totalBytes,
        maxTotalBytes,
        searchIndexBytes,
        maxSearchIndexBytes,
      },
    },
  };
}
