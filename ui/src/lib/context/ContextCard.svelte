<!-- Goal, things to avoid, retouch level and "Apply context" (REQ-L04-05). -->
<script lang="ts">
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import type { ContextSummary } from "../ipc/bindings";
  import ApplyContextDialog from "./ApplyContextDialog.svelte";

  let { context, sessionId }: { context: ContextSummary; sessionId: string } = $props();

  const LEVELS = ["none", "light", "medium", "strong"];
  let applying = $state(false);
  let opener: HTMLButtonElement;

  function close() {
    applying = false;
    // After the dialog is gone; a modal dialog keeps the focus inside while open.
    queueMicrotask(() => opener.focus());
  }
</script>

<section aria-label={t(context.nameKey)}>
  <p><strong>{t(context.goalKey)}</strong></p>
  {#if context.avoidKeys.length}
    <p>{t("common.context.avoid_heading")}</p>
    <ul>
      {#each context.avoidKeys as key (key)}
        <li>{t(key)}</li>
      {/each}
    </ul>
  {/if}
  <p>{t("common.context.level_line", { level: t(`common.context.level.${LEVELS[context.level] ?? "none"}`) })}</p>
  <button
    bind:this={opener}
    type="button"
    data-help-key="context.apply.button"
    use:help={"context.apply.button"}
    onclick={() => (applying = true)}
  >
    {tTool("context.apply.button", "label")}
  </button>
</section>
{#if applying}
  <ApplyContextDialog {sessionId} hasPreset={context.recommendedPresetIds.length > 0} onclose={close} />
{/if}

<style>
  section {
    display: grid;
    gap: var(--sp-1);
    overflow-wrap: anywhere;
  }
  p,
  ul {
    margin: 0;
  }
  button {
    white-space: normal;
  }
</style>
