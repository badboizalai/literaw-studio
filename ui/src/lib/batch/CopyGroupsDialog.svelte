<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { help } from "../help/help.action";
  import { locale, t } from "../i18n";
  import type { CopyGroup } from "../ipc/bindings";
  import { groupTool, visibleGroups } from "./store.svelte";

  let { mode, initial, targets, busy, onconfirm, onclose }: {
    mode: "copy" | "sync";
    initial: CopyGroup[];
    targets: number;
    busy: boolean;
    onconfirm: (groups: CopyGroup[], retouchScale?: number) => Promise<number>;
    onclose: () => void;
  } = $props();

  let panel: HTMLDialogElement;
  let groups = $state<CopyGroup[]>(untrack(() => [...initial]));
  let amountPct = $state(100);
  let skippedMasks = $state(0);
  const uid = $props.id();
  const amountId = `${uid}-retouch-amount`;
  const tool = $derived(mode === "copy" ? "batch.copy.paste" : "batch.sync.settings");
  const retouchSelected = $derived(groups.includes("retouch"));
  const amountLabel = $derived(new Intl.NumberFormat(locale.current, { style: "percent" }).format(amountPct / 100));

  onMount(() => {
    panel.showModal();
    return () => panel.close();
  });

  async function confirm(event: SubmitEvent) {
    event.preventDefault();
    if (!busy && groups.length && !skippedMasks) {
      skippedMasks = await onconfirm(groups, retouchSelected ? amountPct / 100 : undefined);
    }
  }
</script>

<dialog
  bind:this={panel}
  aria-labelledby={uid}
  oncancel={(event) => {
    event.preventDefault();
    if (!busy) onclose();
  }}
  onkeydown={(event) => event.stopPropagation()}
>
  <h2 id={uid}>{t(mode === "copy" ? "common.menu.edit.copy_settings" : "batch.sync.settings.label")}</h2>
  {#if mode === "sync"}<p>{t("common.batch.dialog.targets", { count: targets })}</p>{/if}
  <form onsubmit={confirm}>
    <fieldset disabled={busy || skippedMasks > 0}>
      <legend>{t("common.batch.dialog.groups")}</legend>
      <div class="groups">
        {#each visibleGroups as group (group)}
          {const key = $derived(groupTool(group))}
          <label>
            <input type="checkbox" value={group} bind:group={groups} data-help-key={key} {@attach (node) => help(node, key).destroy} />
            {t(`${key}.label`)}
          </label>
        {/each}
      </div>
      <p class="scope-note">{t("common.batch.dialog.retouch_scope")}</p>
      {#if retouchSelected}
        <div class="retouch-amount">
          <label for={amountId}>{t("batch.retouch.amount_scale.label")}</label>
          <input
            id={amountId}
            type="range"
            min="0"
            max="150"
            step="1"
            bind:value={amountPct}
            aria-valuetext={amountLabel}
            data-help-key="batch.retouch.amount_scale"
            {@attach (node) => help(node, "batch.retouch.amount_scale").destroy}
          />
          <output for={amountId}>{amountLabel}</output>
        </div>
      {/if}
    </fieldset>
    {#if skippedMasks}
      <p role="status">{t("common.batch.dialog.skipped_masks", { count: skippedMasks })}</p>
    {/if}
    <footer>
      <button type="button" disabled={busy} data-help-key={tool} {@attach (node) => help(node, tool).destroy} onclick={onclose}>
        {t(skippedMasks ? "common.button.close" : "common.button.cancel")}
      </button>
      {#if !skippedMasks}
        <button type="submit" disabled={busy || !groups.length} data-help-key={tool} {@attach (node) => help(node, tool).destroy}>
          {t("common.button.ok")}
        </button>
      {/if}
    </footer>
  </form>
</dialog>

<style>
  dialog {
    max-width: min(34rem, 90vw);
    max-height: 90vh;
    color: var(--text-primary);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
  }
  dialog::backdrop { background: rgb(0 0 0 / 60%); }
  .groups {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-2);
  }
  .scope-note {
    margin: var(--sp-2) 0 0;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }
  .retouch-amount {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    padding-top: var(--sp-4);
  }
</style>
