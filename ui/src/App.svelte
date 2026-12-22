<script lang="ts">
  import AppShell from "./lib/shell/AppShell.svelte";
  import { applyTheme } from "./lib/shell/theme/apply";
  import "./lib/shell/theme/tokens.css";

  // Defaults until the settings store (T-U01-05) reads settings.ui.
  applyTheme();
  const dev = import.meta.env.DEV;
</script>

<AppShell />

{#if dev}
  {#await import("./lib/help/DevHelpOverlay.svelte") then overlay}<overlay.default />{/await}
{/if}
