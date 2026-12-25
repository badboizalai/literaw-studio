import MarkdownIt from "markdown-it";
import MiniSearch, { type Options, type SearchResult } from "minisearch";
import { fold } from "../../../ui/src/lib/text/fold.ts";

export type GuideLocale = "vi" | "en";

/** Document indexed by MiniSearch: one H2/H3 section with an explicit {#id}. */
export interface IndexDoc {
  id: string;
  title: string;
  pageTitle: string;
  keywords: string;
  body: string;
  snippetSrc: string;
}

const MAX_BODY_CHARS = 4000;
const TOKEN_RE = /[\p{L}\p{N}]+/gu;
const STOP_WORDS: Record<GuideLocale, ReadonlySet<string>> = {
  vi: new Set(["la", "va", "cua", "cho"]),
  en: new Set(["the", "a", "an", "of", "to"]),
};

const md = new MarkdownIt("commonmark", { html: false, linkify: false, typographer: false }).enable("table");
type Token = ReturnType<typeof md.parse>[number];

const inlinePlain = (inline: Token): string =>
  (inline.children ?? [])
    .map((c) => (c.type === "softbreak" || c.type === "hardbreak" ? " " : c.type === "image" ? "" : c.content))
    .join("");

const cleanBodyChunk = (text: string): string =>
  text
    .replace(/\[\[try:[A-Za-z0-9_.]+\]\]/g, " ")
    .replace(/\[\[shortcuts:[a-z]+\]\]/g, " ")
    .replace(/\s*\{recipe=[a-z0-9_]+\}/g, "");

/** Extracts one IndexDoc per H2/H3 section that has an explicit `{#id}` anchor. */
export function extractSearchDocs(
  body: string,
  meta: { file: string; title: string; keywords: string[] },
): IndexDoc[] {
  const tokens = md.parse(body, {});
  const sections: { id: string; title: string; parts: string[] }[] = [];
  let current: { id: string; title: string; parts: string[] } | undefined;

  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i];
    if (token.type === "heading_open") {
      const level = Number(token.tag[1]);
      if (level === 2 || level === 3) {
        const headingText = inlinePlain(tokens[i + 1]);
        const m = /\s*\{#([a-z0-9-]+)\}$/.exec(headingText);
        if (m) {
          current = { id: m[1], title: headingText.slice(0, m.index).trim(), parts: [] };
          sections.push(current);
        } else {
          current = undefined;
        }
      }
    } else if (current) {
      if (token.type === "inline" && tokens[i - 1]?.type !== "heading_open") {
        const chunk = cleanBodyChunk(inlinePlain(token)).trim();
        if (chunk) current.parts.push(chunk);
      } else if (token.type === "fence" || token.type === "code_block") {
        const chunk = token.content.trim();
        if (chunk) current.parts.push(chunk);
      }
    }
  }

  const keywords = meta.keywords.join(" ");
  return sections.map((sec) => {
    const plainBody = sec.parts.join(" ").replace(/\s+/g, " ").trim().slice(0, MAX_BODY_CHARS);
    return {
      id: `${meta.file}#${sec.id}`,
      title: sec.title,
      pageTitle: meta.title,
      keywords,
      body: plainBody,
      snippetSrc: plainBody,
    };
  });
}

/** Shared MiniSearch options per SPEC-U06 contracts/guide-build.md §4. */
export function miniSearchOptions(locale: GuideLocale): Options<IndexDoc> {
  const stops = STOP_WORDS[locale];
  return {
    fields: ["title", "keywords", "body"],
    storeFields: ["title", "pageTitle", "snippetSrc"],
    tokenize: (text: string) => text.match(TOKEN_RE) ?? [],
    processTerm: (term: string) => {
      const folded = fold(term);
      return stops.has(folded) ? null : folded;
    },
    searchOptions: {
      boost: { title: 3, keywords: 2, body: 1 },
      prefix: true,
      fuzzy: (term: string) => (term.length >= 5 ? 1 : 0),
      combineWith: "AND",
    },
  };
}

export function buildSearchIndex(docs: IndexDoc[], locale: GuideLocale): MiniSearch<IndexDoc> {
  const index = new MiniSearch<IndexDoc>(miniSearchOptions(locale));
  index.addAll(docs);
  return index;
}

export function serializeSearchIndex(docs: IndexDoc[], locale: GuideLocale): string {
  return JSON.stringify(buildSearchIndex(docs, locale));
}

export function loadSearchIndex(json: string, locale: GuideLocale): MiniSearch<IndexDoc> {
  return MiniSearch.loadJSON<IndexDoc>(json, miniSearchOptions(locale));
}

/** Searches a loaded index with AND -> OR fallback and quoted-phrase post-filtering. */
export function searchGuideIndex(
  index: MiniSearch<IndexDoc>,
  rawQuery: string,
  limit = 20,
): SearchResult[] {
  const phrases = [...rawQuery.matchAll(/"([^"]+)"/g)]
    .map((m) => fold(m[1]).replace(/\s+/g, " ").trim())
    .filter(Boolean);
  const cleanQuery = rawQuery.replace(/"/g, " ").trim();
  if (!cleanQuery) return [];

  let hits = index.search(cleanQuery, { combineWith: "AND" });
  if (hits.length === 0 && phrases.length === 0) {
    hits = index.search(cleanQuery, { combineWith: "OR" });
  }
  if (phrases.length > 0) {
    hits = hits.filter((hit) => {
      const hay = fold(`${String(hit.title ?? "")} ${String(hit.snippetSrc ?? "")}`).replace(/\s+/g, " ");
      return phrases.every((p) => hay.includes(p));
    });
  }
  return hits.slice(0, limit);
}
