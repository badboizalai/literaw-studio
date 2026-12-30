<script lang="ts">
  import { onMount } from "svelte";
  import { trapTab } from "../export/ExportDialog.svelte";
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import type { ToolKey } from "../i18n/keys.gen";
  import ToastHost from "../shell/hosts/ToastHost.svelte";
  import type { UiLevel } from "../shell/registry/panels";
  import { settingsRegistry } from "./registry";
  import type { SearchHit } from "./search";
  import { settings } from "./store.svelte";

  // shortcut: level is fixed at "basic"; pass the live U01 mode once the shell has one.
  let { onclose, level = "basic", registry = settingsRegistry }: {
    onclose: () => void;
    level?: UiLevel;
    registry?: typeof settingsRegistry;
  } = $props();

  let query = $state("");
  let found = $state.raw<ToolKey>();
  let input: HTMLInputElement;

  const sections = $derived(registry.list(level));
  const current = $derived(sections.find((s) => s.id === settings.section) ?? sections[0]);
  const hits = $derived(
    query.trim() ? registry.search(query).filter((h) => sections.some((s) => s.id === h.sectionId)) : null,
  );
  const titleOf = (id: string) => t(sections.find((s) => s.id === id)!.titleKey);

  function pick(hit: SearchHit) {
    settings.section = hit.sectionId;
    found = hit.control;
  }

  /** Scrolls to and highlights the control picked from the results, once its section has loaded. */
  function reveal(node: HTMLElement) {
    if (!found) return;
    const control = node.querySelector<HTMLElement>(`[data-help-key="${found}"]`);
    control?.setAttribute("data-found", "");
    control?.scrollIntoView?.({ block: "center" });
    return { destroy: () => control?.removeAttribute("data-found") };
  }

  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation(); // shell shortcuts must not act behind the page
    if (event.isComposing || event.keyCode === 229) return;
    if (event.key === "Tab") return trapTab(event);
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    }
  }

  onMount(() => {
    const opener = document.activeElement;
    input.focus();
    return () => {
      if (opener instanceof HTMLElement) opener.focus();
    };
  });
</script>

<div class="page" role="dialog" aria-modal="true" aria-labelledby="settings-title" tabindex="-1" {onkeydown}>
  <header>
    <h2 id="settings-title">{t("common.settings.title")}</h2>
    <button type="button" data-help-key="common.shell.settings" use:help={"common.shell.settings"} onclick={onclose}
      >{t("common.button.close")}</button
    >
  </header>
  <div class="side">
    <input
      type="search"
      bind:this={input}
      bind:value={query}
      aria-label={tTool("common.settings.search", "label")}
      placeholder={tTool("common.settings.search", "label")}
      data-help-key="common.settings.search"
      use:help={"common.settings.search"}
    />
    <nav aria-label={t("common.settings.title")}>
      {#if hits}
        {#each hits as hit (`${hit.sectionId} ${hit.control}`)}
          <button type="button" data-help-key="common.settings.search" onclick={() => pick(hit)}
            >{hit.control ? `${titleOf(hit.sectionId)} › ${tTool(hit.control, "label")}` : titleOf(hit.sectionId)}</button
          >
        {:else}
          <p role="status">{t("common.settings.search_empty")}</p>
        {/each}
      {:else}
        {#each sections as s (s.id)}
          <button type="button" data-help-key="common.shell.settings" aria-current={s === current ? "page" : undefined} onclick={() => pick({ sectionId: s.id, score: 0 })}
            >{t(s.titleKey)}</button
          >
        {/each}
      {/if}
    </nav>
  </div>
  <section>
    {#if current?.component}
      <h3>{t(current.titleKey)}</h3>
      {#key `${current.id} ${found}`}
        {#await current.component() then loaded}
          <div use:reveal><loaded.default /></div>
        {/await}
      {/key}
    {/if}
  </section>
  <ToastHost onguide={onclose} />
</div>

<style>
  .page {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: grid;
    grid-template: "head head" auto "side body" minmax(0, 1fr) / 16rem minmax(0, 1fr);
    background: var(--bg-elevated);
    color: var(--text-primary);
  }
  header {
    grid-area: head;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--sp-3) var(--sp-5);
    border-bottom: 1px solid var(--border);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-xl);
  }
  .side {
    grid-area: side;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-3);
    overflow: auto;
    border-right: 1px solid var(--border);
  }
  nav {
    display: flex;
    flex-direction: column;
  }
  nav button {
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    padding: var(--sp-2);
  }
  [aria-current="page"] {
    font-weight: 600;
  }
  section {
    grid-area: body;
    overflow: auto;
    padding: var(--sp-5);
  }
  section :global([data-found]) {
    outline: 2px solid var(--accent);
  }
</style>
