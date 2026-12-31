<script lang="ts">
  import AiStatusBadge from "../../ai/AiStatusBadge.svelte";
  import StatusBar from "../StatusBar.svelte";

  let { zoom }: { zoom?: number } = $props();
</script>

<div class="status-footer">
  <StatusBar {zoom} />
  <AiStatusBadge />
</div>

<style>
  .status-footer {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
</style>
