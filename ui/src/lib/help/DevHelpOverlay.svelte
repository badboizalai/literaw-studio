<!-- Dev only (REQ-U05-12): warns about keys without content; Ctrl+Alt+H outlines them in red. -->
<script lang="ts">
  import { locale, t } from "../i18n";
  import { helpRegistry } from "./registry.svelte";

  let shown = $state(false);
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- write-only memo, never rendered
  const warned = new Set<string>();
  const missing = $derived(helpRegistry.missing(locale.current));

  $effect(() => {
    for (const key of missing) {
      const id = `${locale.current}:${key}`;
      if (warned.has(id)) continue;
      warned.add(id);
      console.warn(`help: ${t("common.tooltip.dev_missing_key", { key })} (${locale.current})`);
    }
  });

  $effect(() => {
    if (!shown) return;
    const nodes = missing.flatMap(helpRegistry.elements) as HTMLElement[];
    for (const node of nodes) node.style.outline = "2px solid red";
    return () => nodes.forEach((node) => (node.style.outline = ""));
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.ctrlKey && e.altKey && e.code === "KeyH" && !e.repeat) shown = !shown;
  }
</script>

<svelte:window {onkeydown} />

{#if shown}
  <ul>
    {#each missing as key (key)}
      <li>{t("common.tooltip.dev_missing_key", { key })}</li>
    {/each}
  </ul>
{/if}

<style>
  ul {
    position: fixed;
    right: 8px;
    bottom: 8px;
    z-index: 1001;
    max-height: 40vh;
    overflow: auto;
    margin: 0;
    padding: 8px 12px;
    list-style: none;
    border: 2px solid red;
    background: var(--bg-elevated, #2a2a2a);
    color: var(--text-primary, #f2f2f2);
    font-size: 12px;
  }
</style>
