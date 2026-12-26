<script lang="ts">
  import { onMount, tick, untrack, type Snippet } from "svelte";
  import { help, helpController } from "../help/help.action";
  import { locale, t, tTool } from "../i18n";
  import { settings, setSettings } from "../settings/store.svelte";
  import type { ModuleId, PanelRegistry, UiLevel } from "../shell/registry/panels";
  import { guideAssets, type GuideToc } from "./guideAssets";
  import { createGuideNav } from "./guideNav.svelte";
  import GuidePage from "./GuidePage.svelte";
  import GuideSearch from "./GuideSearch.svelte";
  import { focusTryControl, type TrySession } from "./tryResolver";
  import { moduleAnchors, type GuideRef } from "./moduleAnchors";

  let { module, space, children, registry, level, ontry }: {
    module: ModuleId;
    space: number;
    children: Snippet;
    registry: PanelRegistry;
    level: UiLevel;
    ontry: (session: TrySession) => void;
  } = $props();
  let panel: HTMLDivElement;
  let stopTryFocus: (() => void) | undefined;
  let search = $state<ReturnType<typeof GuideSearch>>();
  const lang = $derived(locale.current === "en" ? "en" : "vi");
  const nav = createGuideNav(() => lang);
  let toc = $state.raw<GuideToc>();
  const clamp = (width: number) => Math.min(640, Math.max(320, Math.round(width)));
  let pendingWidth = $state<number>();
  let drag = $state<{ id: number; x: number; start: number; width: number }>();
  const savedWidth = $derived((settings.value?.ui as { guide_width?: unknown } | undefined)?.guide_width);
  const width = $derived(drag?.width ?? pendingWidth ??
    (typeof savedWidth === "number" && Number.isFinite(savedWidth) ? clamp(savedWidth) : 400));
  const overlay = $derived(nav.visible && space - width < 480);
  let save = Promise.resolve();

  // Locale changes use the same history entry.
  $effect(() => {
    const currentLocale = lang;
    untrack(() => {
      if (nav.visible && nav.current?.locale !== currentLocale) void nav.reload();
    });
  });
  $effect(() => {
    const currentLocale = lang;
    if (!nav.visible) return;
    let cancelled = false;
    toc = undefined;
    void guideAssets.toc(currentLocale).then((value) => {
      if (!cancelled) toc = value;
    }).catch(() => {});
    return () => { cancelled = true; };
  });

  let helpEvent = false;
  let clearHelpEvent: ReturnType<typeof setTimeout>;
  onMount(() => {
    window.addEventListener("help:open-guide", onHelp);
    window.addEventListener("keydown", onWindowKey);
    return () => {
      window.removeEventListener("help:open-guide", onHelp);
      window.removeEventListener("keydown", onWindowKey);
      clearTimeout(clearHelpEvent);
      stopTryFocus?.();
    };
  });

  function onHelp(event: Event) {
    const detail = (event as CustomEvent<{ anchor?: GuideRef; sourceKey?: string }>).detail;
    helpEvent = true;
    clearTimeout(clearHelpEvent);
    // A native event can run microtasks between F05's capture listener and our bubble listener.
    clearHelpEvent = setTimeout(() => { helpEvent = false; }, 0);
    void nav.open(detail?.anchor, { sourceKey: detail?.sourceKey });
  }

  function onWindowKey(event: KeyboardEvent) {
    if (event.key !== "F1" || event.repeat) return;
    event.preventDefault();
    const openModule = () => {
      if (!helpEvent && helpController.state.phase !== "l2") void nav.open(moduleAnchors[module]);
      helpEvent = false;
    };
    if (helpEvent || helpController.state.phase === "l2") {
      helpEvent = false;
      return;
    }
    // Synthetic events dispatched directly on window run listeners in registration order (AT_TARGET).
    if (event.target === window) queueMicrotask(openModule);
    else openModule();
  }

  function close() {
    drag = undefined;
    nav.close();
  }

  async function tryControl(session: TrySession, panelId: string, key: string) {
    if (overlay) close();
    ontry(session);
    await tick();
    stopTryFocus?.();
    if (panel?.isConnected) stopTryFocus = focusTryControl(panel, panelId, key);
  }

  function onkeydown(event: KeyboardEvent) {
    const slash = event.key === "/" && !event.ctrlKey && !event.altKey && !event.metaKey &&
      !(event.target instanceof HTMLInputElement);
    const find = event.key.toLowerCase() === "f" && event.ctrlKey && !event.altKey && !event.shiftKey;
    if (slash || find) {
      event.preventDefault();
      event.stopPropagation();
      search?.focus();
    } else if (event.altKey && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === "ArrowLeft") void nav.back();
      else void nav.forward();
    } else if (!event.ctrlKey && !event.altKey && !event.metaKey && event.key !== "F1" && event.key !== "F6") {
      event.stopPropagation();
      if (event.key === "Escape") {
        event.preventDefault();
        close();
      }
    }
  }

  function saveWidth(next: number) {
    pendingWidth = next;
    save = save.then(() => setSettings({ ui: { guide_width: next } })).catch(console.warn).then(() => {
      if (pendingWidth === next) pendingWidth = undefined;
    });
  }

  function startResize(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (event.button !== 0 || drag) return;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    drag = { id: event.pointerId, x: event.clientX, start: width, width };
  }

  function resize(event: PointerEvent) {
    if (drag?.id === event.pointerId) drag.width = clamp(drag.start + drag.x - event.clientX);
  }

  function endResize(event: PointerEvent) {
    if (drag?.id !== event.pointerId) return;
    resize(event);
    const next = drag.width;
    drag = undefined;
    if (next !== width) saveWidth(next);
  }

  function cancelResize(event: PointerEvent) {
    if (drag?.id === event.pointerId) drag = undefined;
  }

  function resizeWithKey(event: KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    const next = clamp(width + (event.key === "ArrowLeft" ? 16 : -16));
    if (next !== width) saveWidth(next);
  }
</script>

<div class="right">
  <div class="panel" inert={overlay} bind:this={panel}>
    {@render children()}
  </div>
  {#if nav.visible}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions (Keep local shortcuts in the drawer.) -->
    <aside data-guide-drawer tabindex="-1" aria-label={t("common.guide.title")} {onkeydown}
      {@attach (node) => node.focus()} class={{ overlay }} style:width={`${width}px`}>
      <header>
        <strong>{t("common.guide.title")}</strong>
        <button type="button" data-help-key="common.guide.back" {@attach (node) => help(node, "common.guide.back").destroy}
          aria-label={tTool("common.guide.back", "label")} disabled={!nav.canBack}
          onclick={() => void nav.back()}>←</button>
        <button type="button" data-help-key="common.guide.forward" {@attach (node) => help(node, "common.guide.forward").destroy}
          aria-label={tTool("common.guide.forward", "label")} disabled={!nav.canForward}
          onclick={() => void nav.forward()}>→</button>
        <button type="button" data-help-key="common.guide.close" {@attach (node) => help(node, "common.guide.close").destroy}
          aria-label={tTool("common.guide.close", "label")} onclick={close}>×</button>
      </header>
      <GuideSearch bind:this={search} locale={lang} onopen={(ref) => void nav.open(ref)} />
      {#if nav.current?.missing}<p class="notice" role="status">{t("common.guide.not_found")}</p>{/if}
      {#if nav.current?.fallback || nav.current?.draft}
        <p class="notice">{t(nav.current.fallback ? "common.guide.untranslated" : "common.guide.draft")}</p>
      {/if}
      <div class="reading" id="guide-reading">
        {#if toc}
          <details>
            <summary>{t("common.guide.toc")}</summary>
            <ul>
              {#each toc.pages as page (page.file)}
                <li>
                  <a href={`guide://${page.file}`} onclick={(e) => { e.preventDefault(); void nav.open(`${page.file}#`); }}>
                    {page.title}
                  </a>
                  <ul>
                    {#each page.sections.filter((section) => section.level === 2) as section (section.id)}
                      <li>
                        <a href={`guide://${page.file}#${section.id}`}
                          onclick={(e) => { e.preventDefault(); void nav.open(`${page.file}#${section.id}`); }}>
                          {section.title}
                        </a>
                      </li>
                    {/each}
                  </ul>
                </li>
              {/each}
            </ul>
          </details>
        {/if}
        {#if nav.current}
          <GuidePage entry={nav.current} {registry} {level} ontry={tryControl} onopen={(ref) => void nav.open(ref)} />
        {/if}
      </div>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (Keyboard-operable separator.) -->
      <div class="splitter" role="separator" tabindex="0" aria-orientation="vertical"
        data-help-key="view.panel.resize" {@attach (node) => help(node, "view.panel.resize").destroy}
        aria-label={tTool("view.panel.resize", "label")} aria-controls="guide-reading"
        aria-valuemin={320} aria-valuemax={640} aria-valuenow={width}
        onkeydown={resizeWithKey} onpointerdown={startResize} onpointermove={resize} onpointerup={endResize}
        onpointercancel={cancelResize} onlostpointercapture={cancelResize}></div>
    </aside>
  {/if}
</div>

<style>
  .right { display: flex; height: 100%; position: relative; }
  .panel { display: flex; min-height: 0; }
  aside {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    min-height: 0;
    position: relative;
    background: var(--bg-panel);
    border-inline-start: 1px solid var(--border);
  }
  .overlay { position: absolute; inset-block: 0; inset-inline-end: 0; z-index: 1; }
  header { display: flex; align-items: center; flex-wrap: wrap; gap: 0.5rem; padding: 0.5rem 0.75rem; }
  header strong { margin-inline-end: auto; }
  header button { min-width: 24px; min-height: 24px; }
  .notice { margin: 0.25rem 0.75rem; }
  .reading { overflow: auto; padding: 0 0.75rem; }
  .splitter { position: absolute; inset-block: 0; inset-inline-start: 0; width: 8px; cursor: col-resize; touch-action: none; }
</style>
