<script lang="ts">
  import { help } from "../help/help.action";
  import { available, locale, setLocale, tTool } from "../i18n";
  import { keyParts } from "./ModuleTabs.svelte";
  import { DEFAULT_SHORTCUTS } from "./registry/shortcuts";

  const shortcut = keyParts(DEFAULT_SHORTCUTS.find((a) => a.actionId === "shell.switch_language")!.keys[0]);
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
