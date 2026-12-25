<script lang="ts">
  import { help } from "../help/help.action";
  import { effectiveShortcuts } from "../help/HelpTipBody.svelte";
  import { available, locale, setLocale, tTool } from "../i18n";
  import { keyParts } from "./ModuleTabs.svelte";

  const shortcut = $derived.by(() => {
    const combo = effectiveShortcuts.actions.find((a) => a.actionId === "shell.switch_language")?.keys[0];
    return combo ? keyParts(combo) : undefined;
  });
</script>

<div role="group" aria-label={tTool("common.shell.language", "label")}>
  {#each available() as { id, name } (id)}
    <button
      type="button"
      aria-pressed={locale.current === id}
      aria-label="{id.toUpperCase()} {name}"
      data-locale={id}
      data-help-key="common.shell.language"
      use:help={{ key: "common.shell.language", shortcut }}
      onclick={() => setLocale(id)}>{id.toUpperCase()}</button
    >
  {/each}
</div>

<style>
  [role="group"] {
    display: flex;
  }
  [aria-pressed="true"] {
    box-shadow: inset 0 -2px var(--accent);
  }
</style>
