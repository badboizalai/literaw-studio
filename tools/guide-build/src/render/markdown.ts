import { readFileSync } from "node:fs";
import { join } from "node:path";
import MarkdownIt from "markdown-it";
import { readWebp } from "../../../i18n-check/src/rules/help/mediaWebp.ts";

export type Code =
  | "GUIDE-FM"
  | "GUIDE-ANCHOR-MISSING"
  | "GUIDE-LINK"
  | "GUIDE-LINK-EXTERNAL"
  | "GUIDE-IMG"
  | "GUIDE-RAW-HTML";

export interface Issue {
  code: Code;
  /** 1-based line in the Markdown body */
  line: number;
  message: string;
}

export interface Section {
  id: string;
  title: string;
  level: 2 | 3;
  chars: number;
}

type Env = {
  mediaDir: string;
  issues: Issue[];
  sections: Section[];
};

const md = new MarkdownIt("commonmark", { html: false, xhtmlOut: false, linkify: false, typographer: false }).enable("table");
/** Only used to find raw HTML, which `md` would silently print as text. */
const htmlProbe = new MarkdownIt("commonmark", { html: true }).enable("table");
// Links and images are filtered by the core rule below, so rejected URLs never reach the output as text.
md.validateLink = () => true;

md.inline.ruler.before("link", "guide_try", (state, silent) => {
  const re = /\[\[try:([A-Za-z0-9_.]+)\]\]/y;
  re.lastIndex = state.pos;
  const m = re.exec(state.src);
  if (!m) return false;
  if (!silent) state.push("guide_try", "button", 0).content = m[1];
  state.pos = re.lastIndex;
  return true;
});

md.block.ruler.before(
  "paragraph",
  "guide_shortcuts",
  (state, startLine, _endLine, silent) => {
    if (state.sCount[startLine] - state.blkIndent >= 4) return false;
    const line = state.src.slice(state.bMarks[startLine] + state.tShift[startLine], state.eMarks[startLine]);
    const m = /^\[\[shortcuts:([a-z]+)\]\]\s*$/.exec(line);
    if (!m) return false;
    if (!silent) {
      state.push("guide_shortcuts", "div", 0).content = m[1];
      state.line = startLine + 1;
    }
    return true;
  },
  { alt: ["paragraph"] },
);

md.renderer.rules.guide_try = (t, i) => `<button type="button" data-guide-try="${t[i].content}"></button>`;
md.renderer.rules.guide_shortcuts = (t, i) => `<div data-guide-shortcuts="${t[i].content}"></div>\n`;
// Drop the `language-*` class that fences would add.
md.renderer.rules.fence = md.renderer.rules.code_block = (t, i) =>
  `<pre><code>${md.utils.escapeHtml(t[i].content)}</code></pre>\n`;

type Token = ReturnType<typeof md.parse>[number];

const plain = (inline: Token): string =>
  (inline.children ?? []).map((c) => (c.type === "softbreak" ? " " : c.type === "image" ? "" : c.content)).join("");

/** Strips a trailing marker from the last text of an inline token and returns its id. */
function takeMarker(inline: Token, re: RegExp): string | undefined {
  const last = inline.children?.findLast((c) => c.type !== "text" || c.content !== "");
  const m = last?.type === "text" ? re.exec(last.content) : null;
  if (!m) return undefined;
  last!.content = last!.content.slice(0, m.index);
  return m[1];
}

/** `null` = rejected; otherwise the rewritten href. */
function guideHref(href: string): string | null {
  if (/^#[a-z0-9-]+$/.test(href) || /^guide:[a-z0-9/#-]+$/.test(href)) return href;
  const m = /^(\d{2}-[a-z0-9-]+)\.md(#[a-z0-9-]+)?$/.exec(href);
  return m ? `guide://${m[1]}${m[2] ?? ""}` : null;
}

function image(token: Token, env: Env, report: (code: Code, message: string) => void): boolean {
  const src = String(token.attrGet("src") ?? "");
  const alt = (token.children ?? []).map((c) => c.content).join("");
  const name = /^media\/([a-z0-9_-]+\.webp)$/.exec(src)?.[1];
  let info = null;
  try {
    if (name) info = readWebp(readFileSync(join(env.mediaDir, name)));
  } catch {
    // missing file: reported below
  }
  if (!alt.trim()) report("GUIDE-IMG", `ảnh thiếu alt: ${src}`);
  if (!info) {
    report("GUIDE-IMG", `ảnh không tồn tại hoặc không phải media/*.webp: ${src}`);
    return false;
  }
  token.attrs = [
    ["src", `/guide/media/${name}`],
    ["alt", ""], // filled from children by the image renderer
    ["width", String(info.width)],
    ["height", String(info.height)],
    ["loading", "lazy"],
  ];
  return true;
}

function inlineChildren(inline: Token, env: Env, line: number): void {
  const report = (code: Code, message: string) => env.issues.push({ code, line, message });
  const kept: Token[] = [];
  const links: boolean[] = [];
  for (const child of inline.children ?? []) {
    if (child.type === "link_open") {
      const raw = String(child.attrGet("href") ?? "");
      const href = guideHref(raw);
      links.push(href !== null);
      if (href === null) {
        report(/^(https?|mailto|javascript|data|file):/i.test(raw) ? "GUIDE-LINK-EXTERNAL" : "GUIDE-LINK", `link bị chặn: ${raw}`);
        continue;
      }
      child.attrs = [["href", href]];
    } else if (child.type === "link_close") {
      if (!links.pop()) continue;
    } else if (child.type === "image" && !image(child, env, report)) {
      child.type = "text";
      child.content = (child.children ?? []).map((c) => c.content).join("");
    }
    kept.push(child);
  }
  inline.children = kept;
}

md.core.ruler.push("guide", (state) => {
  const env = state.env as Env;
  const tokens = state.tokens;
  const quotes: number[] = [];
  let section: Section | undefined;
  let line = 1;
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i];
    if (token.map) line = token.map[0] + 1;
    if (token.type === "heading_open") {
      const inline = tokens[i + 1];
      const id = takeMarker(inline, /\s*\{#([a-z0-9-]+)\}$/);
      if (id) token.attrSet("id", id);
      const level = Number(token.tag[1]);
      if (level === 2 || level === 3) {
        section = id ? { id, title: plain(inline), level, chars: 0 } : undefined;
        if (section) env.sections.push(section);
        else env.issues.push({ code: "GUIDE-ANCHOR-MISSING", line, message: `H${level} thiếu {#id}: ${plain(inline)}` });
      }
    } else if (token.type === "inline") {
      if (section && tokens[i - 1].type !== "heading_open") section.chars += plain(token).length;
      inlineChildren(token, env, line);
    } else if (token.type === "blockquote_open") {
      quotes.push(i);
    } else if (token.type === "blockquote_close") {
      const open = quotes.pop()!;
      const last = tokens.slice(open, i).findLast((t) => t.type === "inline");
      const recipe = last && takeMarker(last, /\s*\{recipe=([a-z0-9_]+)\}$/);
      if (recipe) {
        tokens[open].tag = token.tag = "section";
        tokens[open].attrSet("data-guide-recipe", recipe);
      }
    } else if (token.type === "th_open") {
      token.attrs = [["scope", "col"]]; // also drops the alignment `style`
    } else if (token.type === "td_open") {
      token.attrs = null;
    }
  }
});

export function renderPage(body: string, mediaDir: string): { html: string; sections: Section[]; issues: Issue[] } {
  const env: Env = { mediaDir, issues: [], sections: [] };
  const html = md.render(body, env);
  for (const token of htmlProbe.parse(body, {})) {
    const found = token.type === "html_block" ? [token] : (token.children ?? []).filter((c) => c.type === "html_inline");
    if (found.length) env.issues.push({ code: "GUIDE-RAW-HTML", line: (token.map?.[0] ?? 0) + 1, message: `HTML thô: ${found[0].content.trim()}` });
  }
  return { html, sections: env.sections, issues: env.issues };
}
