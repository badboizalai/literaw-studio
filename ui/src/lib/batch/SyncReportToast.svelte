<script lang="ts">
  import { help } from "../help/help.action";
  import { has, t } from "../i18n";
  import type { SyncReport_Serialize } from "../ipc/bindings";
  import { groupTool } from "./store.svelte";

  let { report, undo, dismiss, busy, nameOf }: {
    report?: SyncReport_Serialize;
    undo?: () => void;
    dismiss: () => void;
    busy: boolean;
    nameOf: (id: string) => string | undefined;
  } = $props();
  const tool = "batch.sync.settings";
</script>

<div class={{ toast: !!report }}>
  <div role="status">
    {#if report}
      <strong>{t("common.batch.report.title")}</strong>
      <ul class="counts">
        <li>{t("common.batch.report.ok", { count: report.ok })}</li>
        <li>{t("common.batch.report.skipped", { count: report.skippedCount })}</li>
        <li>{t("common.batch.report.failed", { count: report.failedCount })}</li>
        {#if report.limitedCount}<li>{t("common.batch.report.limited", { count: report.limitedCount })}</li>{/if}
      </ul>
    {/if}
  </div>
  {#if report}
    {#if report.skipped.length || report.failed.length}
      <details>
        <summary data-help-key={tool} {@attach (node) => help(node, tool).destroy}>{t("common.batch.report.details")}</summary>
        <ul>
          {#each report.skipped as item, index (index)}
            <li>
              {nameOf(item.imageId) ?? ""} {item.group && item.group !== "liquify" ? t(`${groupTool(item.group)}.label`) : ""}
              {t(`common.batch.reason.${item.reason}`)}
            </li>
          {/each}
          {#each report.failed as item, index (index)}
            {const key = $derived(`common.error.${item.code.slice(2).toLowerCase()}`)}
            <li>{nameOf(item.imageId) ?? ""} {t(has(key) ? key : "common.error.unknown")}</li>
          {/each}
        </ul>
      </details>
    {/if}
    <div class="actions">
      {#if undo}
        <button type="button" disabled={busy} data-help-key={tool} {@attach (node) => help(node, tool).destroy} onclick={undo}>
          {t("common.batch.report.undo")}
        </button>
      {/if}
      <button type="button" data-help-key={tool} {@attach (node) => help(node, tool).destroy} onclick={dismiss}>
        {t("common.button.close")}
      </button>
    </div>
  {/if}
</div>

<style>
  .toast {
    position: fixed;
    inset: auto var(--sp-4) var(--sp-6) auto;
    z-index: 90;
    max-width: min(30rem, 90vw);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--bg-elevated);
  }
  ul { padding-inline-start: var(--sp-5); }
  .counts { margin-block: var(--sp-2); }
  details { max-height: 30vh; overflow: auto; }
  .actions {
    display: flex;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
</style>
