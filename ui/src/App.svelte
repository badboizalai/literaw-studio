<script lang="ts">
  import { onMount } from "svelte";
  import { watchSettings } from "./lib/settings/store.svelte";
  import AppShell from "./lib/shell/AppShell.svelte";
  import { applyTheme } from "./lib/shell/theme/apply";
  import "./lib/shell/theme/tokens.css";

  // Defaults until the stored settings arrive.
  applyTheme();
  onMount(watchSettings);
  const dev = import.meta.env.DEV;
</script>

<AppShell />

{#if dev}
  {#await import("./lib/help/DevHelpOverlay.svelte") then overlay}<overlay.default />{/await}
{/if}
