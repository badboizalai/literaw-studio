import { tick } from "svelte";
import { guideAssets, type GuidePageAsset } from "./guideAssets";
import type { GuideLocale } from "./guideSearch.worker";
import { HOME_ANCHOR, type GuideRef } from "./moduleAnchors";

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
    const page = await resolve(locale, history[index]);
    if (id === request) current = { ...page, locale, shownLocale: page.locale, offsetRatio: 0 };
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
