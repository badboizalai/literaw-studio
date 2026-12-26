import { tick } from "svelte";
import { guideAssets, type GuidePageAsset } from "./guideAssets";
import type { GuideLocale } from "./guideSearch.worker";
import { HOME_ANCHOR, type GuideRef } from "./moduleAnchors";

// The guide article sits directly inside its scroll container.
const readingArticle = () => document.querySelector<HTMLElement>("#guide-reading > article");

// A section runs from its heading to the next one (the last: to the end of the article).
function sections(article: HTMLElement) {
  const headings = [...article.querySelectorAll<HTMLElement>("h1[id], h2[id], h3[id]")];
  return headings.map((heading, i) => {
    const top = heading.getBoundingClientRect().top;
    const end = headings[i + 1]?.getBoundingClientRect().top ?? article.getBoundingClientRect().bottom;
    return { id: heading.id, top, height: end - top };
  });
}

/** The section at the top of the view, and how far into it the reader is. */
function readingPosition() {
  const article = readingArticle();
  if (!article) return;
  const viewTop = article.parentElement!.getBoundingClientRect().top;
  const all = sections(article);
  const section = all.filter((s) => s.top <= viewTop + 1).at(-1) ?? all[0];
  if (section) {
    const offsetRatio = section.height > 0 ? Math.min(1, Math.max(0, (viewTop - section.top) / section.height)) : 0;
    return { anchor: section.id, offsetRatio };
  }
}

/** Call after the heading of `anchor` has been scrolled to the top of the view. */
export function restoreOffset(anchor: string, offsetRatio: number) {
  const article = readingArticle();
  const section = article && sections(article).find((s) => s.id === anchor);
  if (section) article.parentElement!.scrollTop += offsetRatio * section.height;
}

export function createGuideNav(getLocale: () => GuideLocale, resolve = guideAssets.resolve) {
  let history = $state.raw<GuideRef[]>([]);
  let index = $state(-1);
  let visible = $state(false);
  let current = $state.raw<(GuidePageAsset & { locale: GuideLocale; shownLocale: GuideLocale; offsetRatio: number }) | null>(null);
  let request = 0;
  let returnFocus: HTMLElement | undefined;

  async function reload() {
    const id = ++request;
    const locale = getLocale();
    let ref = history[index];
    // A locale switch keeps the reading position; history keeps the refs that were opened.
    const position = current && current.locale !== locale ? readingPosition() : undefined;
    if (position) ref = `${ref.split("#")[0]}#${position.anchor}` as GuideRef;
    const page = await resolve(locale, ref);
    if (id === request) {
      current = { ...page, locale, shownLocale: page.locale, offsetRatio: page.missing ? 0 : position?.offsetRatio ?? 0 };
    }
  }

  async function open(ref: GuideRef = HOME_ANCHOR, origin?: { sourceKey?: string; returnFocus?: HTMLElement }) {
    if (!visible) {
      const active = document.activeElement;
      returnFocus = origin?.returnFocus ?? (active instanceof HTMLElement ? active : undefined);
    }
    visible = true;
    if (history[index] !== ref) {
      history = [...history.slice(0, index + 1), ref].slice(-50);
      index = history.length - 1;
    }
    await reload();
  }

  function move(step: number) {
    const next = index + step;
    if (visible && next >= 0 && next < history.length) {
      index = next;
      return reload();
    }
  }

  return {
    open, reload,
    back: () => move(-1),
    forward: () => move(1),
    close() {
      if (!visible) return;
      const id = ++request;
      visible = false;
      current = null;
      const origin = returnFocus;
      returnFocus = undefined;
      void tick().then(() => {
        if (id === request && origin?.isConnected) origin.focus();
      });
    },
    get current() { return current; },
    get history(): readonly GuideRef[] { return history; },
    get visible() { return visible; },
    get canBack() { return index > 0; },
    get canForward() { return index < history.length - 1; },
  };
}
