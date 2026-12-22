<script lang="ts">
  import { t } from "../i18n";

  let shell: HTMLDivElement;

  // REQ-U01-22: F6 / Shift+F6 cycle the regions, wrapping.
  function cycleRegion(event: KeyboardEvent) {
    if (event.key !== "F6" || event.ctrlKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    const regions = [...shell.querySelectorAll<HTMLElement>("[data-region]")];
    const at = regions.findIndex((r) => r.contains(document.activeElement));
    const step = event.shiftKey ? -1 : 1;
    const next = at < 0 ? (event.shiftKey ? -1 : 0) : at + step;
    regions.at(next % regions.length)?.focus();
  }
</script>

<svelte:window onkeydown={cycleRegion} />

<div class="shell" bind:this={shell}>
  <header data-region="top" tabindex="-1" aria-label={t("common.shell.region.top")}></header>
  <aside data-region="left" tabindex="-1" aria-label={t("common.shell.region.left")}></aside>
  <main data-region="main" tabindex="-1" aria-label={t("common.shell.region.main")}></main>
  <aside data-region="right" tabindex="-1" aria-label={t("common.shell.region.right")}></aside>
  <nav data-region="filmstrip" tabindex="-1" aria-label={t("common.shell.region.filmstrip")}></nav>
  <footer data-region="status" tabindex="-1" aria-label={t("common.shell.region.status")}></footer>
</div>

<style>
  /* index.html's skeleton repeats these tracks */
  .shell {
    display: grid;
    grid-template:
      "top top top" 3rem
      "left main right" minmax(0, 1fr)
      "filmstrip filmstrip filmstrip" 6rem
      "status status status" 1.5rem
      / 280px minmax(0, 1fr) 320px;
    height: 100vh;
  }
  [data-region] {
    background: var(--bg-panel);
    overflow: auto;
  }
  [data-region]:focus {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  header {
    grid-area: top;
    border-bottom: 1px solid var(--border);
  }
  aside[data-region="left"] {
    grid-area: left;
    border-right: 1px solid var(--border);
  }
  main {
    grid-area: main;
    background: var(--bg-canvas-dark);
  }
  aside[data-region="right"] {
    grid-area: right;
    border-left: 1px solid var(--border);
  }
  nav {
    grid-area: filmstrip;
    border-top: 1px solid var(--border);
  }
  footer {
    grid-area: status;
    border-top: 1px solid var(--border);
  }
</style>
