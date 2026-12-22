<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "../i18n";
  import { help, type HelpOptions } from "./help.action";

  // `icon` adds the `?` button, which opens the long help in every mode (TT-10).
  let { icon = false, children, ...options }: HelpOptions & { icon?: boolean; children: Snippet } = $props();

  let handle: ReturnType<typeof help> | undefined;
  function attach(node: HTMLElement, params: HelpOptions) {
    handle = help(node, params);
    return handle;
  }
</script>

<span class="helptip" use:attach={{ ...options }}>
  {@render children()}
  {#if icon}
    <button type="button" data-help-key={options.key} aria-label={t("common.tooltip.explain")} onclick={() => handle?.explain()}
      >?</button
    >
  {/if}
</span>

<style>
  .helptip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
</style>
