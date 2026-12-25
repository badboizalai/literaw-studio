<script lang="ts">
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import type { UiLevel } from "./registry/panels";
  import type { ShellStore } from "./stores/shell.svelte";

  interface Props {
    store: ShellStore;
    onerror?: (e: unknown) => void;
  }
  let { store, onerror }: Props = $props();

  const levels: readonly UiLevel[] = ["oneclick", "basic", "advanced"];
  const run = (p: Promise<unknown>) => void p.catch((e) => onerror?.(e));

  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    const at = levels.indexOf(store.level);
    const to = { ArrowLeft: at - 1, ArrowUp: at - 1, ArrowRight: at + 1, ArrowDown: at + 1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    const level = levels[(to + levels.length) % levels.length];
    run(store.setLevel(level));
    event.currentTarget.parentElement?.querySelector<HTMLElement>(`[data-level="${level}"]`)?.focus();
  }
</script>

<div class="mode-switch">
  <div role="radiogroup" aria-label={t("common.shell.mode_group")}>
    {#each levels as level (level)}
      <button
        type="button"
        role="radio"
        aria-checked={store.level === level}
        tabindex={store.level === level ? 0 : -1}
        data-level={level}
        data-help-key="edit.mode.{level}"
        use:help={`edit.mode.${level}`}
        onclick={() => run(store.setLevel(level))}
        {onkeydown}>{tTool(`edit.mode.${level}`, "label")}</button
      >
    {/each}
  </div>
  {#if store.hiddenEdits > 0}
    <button
      type="button"
      class="hidden-edits"
      data-help-key="edit.mode.hidden_edits"
      use:help={"edit.mode.hidden_edits"}
      aria-label={t("common.shell.hidden_edits_count", { count: store.hiddenEdits })}
      disabled={store.revealTarget === undefined}
      onclick={() => run(store.revealLevel())}
    >
      <span aria-hidden="true">●&#xFE0E; {store.hiddenEdits}</span>
    </button>
  {/if}
</div>

<style>
  .mode-switch,
  [role="radiogroup"] {
    display: flex;
    gap: var(--space-1, 4px);
  }
  [aria-checked="true"] {
    box-shadow: inset 0 -2px var(--accent);
  }
</style>
