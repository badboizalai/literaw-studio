import { HOME_ANCHOR, type GuideRef } from "./moduleAnchors";
import type { GuideLocale } from "./guideSearch.worker";

export interface GuideToc {
  buildHash: string;
  pages: {
    file: string;
    title: string;
    localeStatus: "done" | "draft";
    fallbackFrom?: "vi";
    sections: { id: string; title: string; level: 2 | 3 }[];
  }[];
}

export interface GuidePageAsset {
  ref: GuideRef;
  html: string;
  locale: GuideLocale;
  draft: boolean;
  fallback: boolean;
  missing: boolean;
}

function cached<T>(cache: Map<string, Promise<T>>, key: string, load: () => Promise<T>): Promise<T> {
  let pending = cache.get(key);
  if (!pending) {
    pending = load().catch((error) => {
      cache.delete(key);
      throw error;
    });
    cache.set(key, pending);
  }
  return pending;
}

export function createGuideAssets(fetcher: (url: string) => Promise<Response> = (url) => fetch(url)) {
  const tocs = new Map<string, Promise<GuideToc>>();
  const pages = new Map<string, Promise<{ html: string; anchors: Set<string> }>>();
  async function get(url: string) {
    const response = await fetcher(url);
    if (!response.ok) throw new Error(`Guide asset: ${response.status} ${url}`);
    return response;
  }
  const toc = (locale: GuideLocale) =>
    cached(tocs, locale, async () => (await (await get(`/guide/${locale}/toc.json`)).json()) as GuideToc);

  async function page(locale: GuideLocale, ref: GuideRef) {
    const [file, anchor] = ref.split("#");
    const index = await toc(locale);
    const meta = index.pages.find((entry) => entry.file === file && !entry.fallbackFrom);
    if (!meta) return;
    const url = `/guide/${locale}/pages/${file}.html?v=${index.buildHash}`;
    const { html, anchors } = await cached(pages, url, async () => {
      const html = await (await get(url)).text();
      const template = document.createElement("template");
      template.innerHTML = html; // Packaged, allowlisted build output. Also covers H1 anchors absent from the TOC.
      return { html, anchors: new Set([...template.content.querySelectorAll("h1[id], h2[id], h3[id]")].map((h) => h.id)) };
    });
    if (anchor && !anchors.has(anchor)) return;
    return { ref, html, locale, draft: meta.localeStatus === "draft" };
  }

  async function resolve(locale: GuideLocale, ref: GuideRef): Promise<GuidePageAsset> {
    async function lookup(target: GuideRef) {
      return await page(locale, target).catch(() => undefined) ??
        (locale === "en" ? await page("vi", target).catch(() => undefined) : undefined);
    }
    const validRef = /^\d{2}-[a-z0-9-]+#[a-z0-9-]*$/.test(ref);
    const found = validRef ? await lookup(ref) : undefined;
    if (found) return { ...found, fallback: found.locale !== locale, missing: false };

    console.warn("Guide anchor unavailable", ref);
    const home = ref === HOME_ANCHOR ? undefined : await lookup(HOME_ANCHOR);
    return home ? { ...home, fallback: home.locale !== locale, missing: true } :
      { ref: HOME_ANCHOR, html: "", locale, draft: false, fallback: false, missing: true };
  }

  return { toc, resolve };
}

export const guideAssets = createGuideAssets();
