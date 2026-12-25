<script lang="ts">
  import type { Snippet } from "svelte";
  import { help } from "../help/help.action";
  import { tTool } from "../i18n";

  let {
    label,
    collapsed,
    ontoggle,
    children,
  }: { label: string; collapsed: boolean; ontoggle: () => void; children?: Snippet } = $props();
</script>

<nav data-region="filmstrip" tabindex="-1" aria-label={label}>
  <button type="button" aria-expanded={!collapsed} aria-controls="filmstrip-content"
    aria-label={tTool("view.panel.toggle", "label")}
    data-help-key="view.panel.toggle" use:help={"view.panel.toggle"} onclick={ontoggle}>
    <span aria-hidden="true">{collapsed ? "˄" : "˅"}</span>
  </button>
  <div id="filmstrip-content" hidden={collapsed}>{@render children?.()}</div>
</nav>

<style>
  nav {
    background: var(--bg-panel);
    min-width: 0;
    overflow: auto;
  }
  nav:focus {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  button {
    display: block;
    margin-inline: auto;
    min-width: 24px;
    min-height: 24px;
  }
</style>
