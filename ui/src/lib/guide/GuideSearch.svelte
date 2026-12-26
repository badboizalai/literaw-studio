<script lang="ts">
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import type { GuideLocale } from "./guideSearch.worker";
  import type { GuideRef } from "./moduleAnchors";
  import { searchGuide, type GuideHit } from "./search";

  let { locale, onopen }: { locale: GuideLocale; onopen: (ref: GuideRef) => void } = $props();
  const id = $props.id();
  let input: HTMLInputElement;
  let query = $state("");
  let hits = $state.raw<GuideHit[]>();
  let active = $state(-1);
  let open = $state(false);
  const expanded = $derived(open && !!hits?.length);

  export function focus() {
    input.focus();
    input.select();
  }

  $effect(() => {
    const text = query.trim();
    const options = { locale };
    hits = undefined;
    active = -1;
    if (!text) return;
    let stale = false;
    const timer = setTimeout(() => {
      searchGuide(text, options).then(
        (result) => { if (!stale) hits = result; },
        (error: unknown) => console.warn(error),
      );
    }, 80);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });

  $effect(() => {
    if (expanded && active >= 0) document.getElementById(`${id}-${active}`)?.scrollIntoView?.({ block: "nearest" });
  });

  function choose(hit: GuideHit) {
    open = false;
    onopen(hit.ref);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing || event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!hits?.length) return;
      open = true;
      const step = event.key === "ArrowDown" ? 1 : -1;
      active = active < 0 && step < 0 ? hits.length - 1 : (active + step + hits.length) % hits.length;
    } else if (event.key === "Enter" && expanded) {
      event.preventDefault();
      choose(hits![Math.max(active, 0)]);
    } else if (event.key === "Escape" && expanded) {
      // The first Esc closes only the list; the drawer takes the next one.
      event.preventDefault();
      event.stopPropagation();
      open = false;
    }
  }

  function parts({ snippet, highlights }: GuideHit) {
    let at = 0;
    const out = highlights.map(([start, end]) => {
      const part = [snippet.slice(at, start), snippet.slice(start, end)];
      at = end;
      return part;
    });
    return [...out, [snippet.slice(at), ""]];
  }
</script>

<div class="search" data-guide-search>
  <input bind:this={input} type="text" role="combobox" autocomplete="off" spellcheck="false"
    aria-autocomplete="list" aria-expanded={expanded} aria-controls={`${id}-list`}
    aria-activedescendant={expanded && active >= 0 ? `${id}-${active}` : undefined}
    aria-label={tTool("common.guide.search", "label")} placeholder={t("common.guide.search_placeholder")}
    data-help-key="common.guide.search" {@attach (node) => help(node, "common.guide.search").destroy}
    bind:value={query} {onkeydown} oninput={() => (open = true)} onblur={() => (open = false)} />
  {#if expanded}
    <ul id={`${id}-list`} role="listbox" aria-label={tTool("common.guide.search", "label")}>
      {#each hits! as hit, i (hit.ref)}
        <!-- svelte-ignore a11y_click_events_have_key_events (The combobox input handles the keys.) -->
        <li id={`${id}-${i}`} role="option" aria-selected={i === active}
          onpointerdown={(e) => e.preventDefault()} onclick={() => choose(hit)}>
          <strong>{hit.sectionTitle}</strong>
          <small>{hit.pageTitle}</small>
          <p>{#each parts(hit) as [plain, marked], p (p)}{plain}{#if marked}<mark>{marked}</mark>{/if}{/each}</p>
        </li>
      {/each}
    </ul>
  {/if}
  <p class="status" aria-live="polite">
    {#if hits}{hits.length ? t("common.guide.result_count", { count: hits.length }) : t("common.guide.no_results")}{/if}
  </p>
</div>

<style>
  .search { display: flex; flex-direction: column; min-height: 0; max-height: 60%; padding: 0 0.75rem; }
  input { box-sizing: border-box; width: 100%; min-height: 24px; }
  ul { list-style: none; margin: 0.25rem 0 0; padding: 0; overflow: auto; }
  li { padding: 0.25rem 0.5rem; cursor: pointer; }
  li[aria-selected="true"], li:hover { outline: 2px solid var(--border); outline-offset: -2px; }
  small { margin-inline-start: 0.5rem; }
  li p { margin: 0; }
  .status { margin: 0.25rem 0; }
</style>
