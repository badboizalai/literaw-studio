// Guide search: lazy MiniSearch.loadJSON, quoted phrases, fold -> original highlight mapping.
// Index options mirror tools/guide-build/src/index.ts (serialized index depends on them).
import MiniSearch from "minisearch";
import { fold } from "../text/fold";

export type GuideLocale = "vi" | "en";
export interface GuideSearchOptions {
  locale?: GuideLocale;
  limit?: number;
}
export interface GuideHit {
  ref: `${string}#${string}`;
  pageTitle: string;
  sectionTitle: string;
  snippet: string;
  score: number;
  /** [start, end) UTF-16 ranges in `snippet`. */
  highlights: [number, number][];
}

const TOKEN_RE = /[\p{L}\p{N}]+/gu;
const MAX_HITS = 20;
const SNIPPET_MAX = 160;
const SNIPPET_LEAD = 40;
const STOP_WORDS: Record<GuideLocale, ReadonlySet<string>> = {
  vi: new Set(["la", "va", "cua", "cho"]),
  en: new Set(["the", "a", "an", "of", "to"]),
};

function options(locale: GuideLocale) {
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
      combineWith: "AND" as const,
    },
  };
}

const indexes = new Map<GuideLocale, Promise<ReturnType<typeof loadGuideSearch>>>();

function loadIndex(locale: GuideLocale) {
  let loaded = indexes.get(locale);
  if (!loaded) {
    loaded = fetch(`/guide/${locale}/search-index.json`)
      .then((r) => {
        if (!r.ok) throw new Error(`guide index ${locale}: HTTP ${r.status}`);
        return r.text();
      })
      .then((json) => loadGuideSearch(json, locale));
    loaded.catch(() => indexes.delete(locale));
    indexes.set(locale, loaded);
  }
  return loaded;
}

interface Folded {
  text: string;
  /** folded index -> original UTF-16 start of the producing code point. */
  start: number[];
  /** folded index -> original UTF-16 end, including trailing combining marks. */
  end: number[];
}

function foldWithMap(source: string): Folded {
  const start: number[] = [];
  const end: number[] = [];
  let pos = 0;
  let last = -1;
  for (const cp of source) {
    const next = pos + cp.length;
    const f = fold(cp);
    if (f === "" && last >= 0) {
      for (let k = last; k < start.length; k++) end[k] = next;
    } else {
      last = start.length;
      for (let unit = 0; unit < f.length; unit++) {
        start.push(pos);
        end.push(next);
      }
    }
    pos = next;
  }
  return { text: fold(source), start, end };
}

const withinOne = (a: string, b: string): boolean => {
  if (Math.abs(a.length - b.length) > 1) return false;
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  if (i === a.length && i === b.length) return true;
  const ra = a.slice(i + 1);
  return ra === b.slice(i + 1) || a.slice(i) === b.slice(i + 1) || ra === b.slice(i);
};

function findHighlights(source: string, phrases: string[], terms: string[]): [number, number][] {
  const map = foldWithMap(source);
  const ranges: [number, number][] = [];
  const add = (fs: number, fe: number) => {
    if (fe > fs) ranges.push([map.start[fs], map.end[fe - 1]]);
  };
  for (const phrase of phrases) {
    for (let at = map.text.indexOf(phrase); at >= 0; at = map.text.indexOf(phrase, at + phrase.length)) {
      add(at, at + phrase.length);
    }
  }
  for (const m of map.text.matchAll(TOKEN_RE)) {
    const token = m[0];
    const at = m.index ?? 0;
    for (const term of terms) {
      if (token.startsWith(term)) add(at, at + term.length);
      else if (term.length >= 5 && withinOne(token, term)) add(at, at + token.length);
    }
  }
  ranges.sort((a, b) => a[0] - b[0] || b[1] - a[1]);
  const merged: [number, number][] = [];
  for (const r of ranges) {
    const prev = merged[merged.length - 1];
    if (prev && r[0] < prev[1]) prev[1] = Math.max(prev[1], r[1]);
    else merged.push([r[0], r[1]]);
  }
  return merged;
}

function snippetOf(source: string, highlights: [number, number][]) {
  if (source.length <= SNIPPET_MAX) return { snippet: source, highlights };
  let from = highlights.length ? Math.max(0, highlights[0][0] - SNIPPET_LEAD) : 0;
  let to = Math.min(source.length, from + SNIPPET_MAX);
  from = Math.max(0, to - SNIPPET_MAX);
  const continuation = /[\uDC00-\uDFFF]|\p{M}/u;
  while (continuation.test(source[from])) from++;
  while (continuation.test(source[to])) to--;
  const kept = highlights
    .filter(([s, e]) => s >= from && e <= to)
    .map(([s, e]): [number, number] => [s - from, e - from]);
  return { snippet: source.slice(from, to), highlights: kept };
}

/** Returns the synchronous search API for a loaded locale index. */
export function loadGuideSearch(json: string, locale: GuideLocale) {
  const index = MiniSearch.loadJSON(json, options(locale));
  const stops = STOP_WORDS[locale];

  return function searchGuide(rawQuery: string, limit = MAX_HITS): GuideHit[] {
    const query = rawQuery.normalize("NFC");
    const phrases = [...query.matchAll(/"([^"]+)"/g)]
      .map((m) => fold(m[1]).replace(/\s+/g, " ").trim())
      .filter(Boolean);
    const clean = fold(query.replace(/"/g, " ")).trim();
    if (!clean || limit <= 0) return [];

    let hits = index.search(clean);
    if (hits.length === 0 && phrases.length === 0) hits = index.search(clean, { combineWith: "OR" });
    if (phrases.length > 0) {
      hits = hits.filter(({ snippetSrc }) => {
        const body = fold(String(snippetSrc));
        return phrases.every((phrase) => body.includes(phrase));
      });
    }

    const unquoted = fold(query.replace(/"[^"]*"/g, " "));
    const terms = (unquoted.match(TOKEN_RE) ?? []).filter((term) => !stops.has(term));
    return hits.slice(0, Math.min(limit, MAX_HITS)).map((hit) => {
      const source = String(hit.snippetSrc);
      return {
        ref: hit.id as GuideHit["ref"],
        pageTitle: String(hit.pageTitle),
        sectionTitle: String(hit.title),
        score: hit.score,
        ...snippetOf(source, findHighlights(source, phrases, terms)),
      };
    });
  };
}

export async function runGuideSearch(query: string, { locale = "vi", limit }: GuideSearchOptions = {}): Promise<GuideHit[]> {
  if (!query.trim()) return [];
  const searchGuide = await loadIndex(locale);
  return searchGuide(query, limit);
}

export interface SearchRequest {
  id: number;
  query: string;
  options: GuideSearchOptions;
}

export type SearchReply = { id: number; hits: GuideHit[] } | { id: number; error: string };

declare const WorkerGlobalScope: unknown;
if (typeof WorkerGlobalScope !== "undefined" && typeof self !== "undefined") {
  const scope = self as unknown as {
    onmessage: ((event: MessageEvent<SearchRequest>) => void) | null;
    postMessage(reply: SearchReply): void;
  };
  scope.onmessage = ({ data }) => {
    runGuideSearch(data.query, data.options).then(
      (hits) => scope.postMessage({ id: data.id, hits }),
      (e: unknown) => scope.postMessage({ id: data.id, error: String(e) }),
    );
  };
}
