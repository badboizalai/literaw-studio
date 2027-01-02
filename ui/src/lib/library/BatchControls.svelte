<script lang="ts">
  import { onMount, tick } from "svelte";
  import CopyGroupsDialog from "../batch/CopyGroupsDialog.svelte";
  import MatchDialog from "../batch/MatchDialog.svelte";
  import SyncReportToast from "../batch/SyncReportToast.svelte";
  import { createBatchStore, initialGroups, type LiquifySummary } from "../batch/store.svelte";
  import { help } from "../help/help.action";
  import { t } from "../i18n";
  import type { CopyGroup } from "../ipc/bindings";
  import { settings } from "../settings/store.svelte";
  import { toasts } from "../shell/hosts/ToastHost.svelte";
  import type { Selection } from "./selection";

  let { selection, fail, nameOf, offline = false }: {
    selection: Selection;
    fail: (error: unknown) => void;
    nameOf: (id: string) => string | undefined;
    offline?: boolean;
  } = $props();

  const store = createBatchStore((error) => fail(error));
  type Mode = "copy" | "sync";
  type PendingLiquify =
    | ({ mode: "sync"; source: string; targets: string[]; groups: CopyGroup[]; retouchScale?: number } & LiquifySummary)
    | ({ mode: "paste"; targets: string[]; retouchScale?: number } & LiquifySummary);
  let dialog = $state.raw<{ mode: Mode; source: string; targets: string[]; initial: CopyGroup[] }>();
  let liquifyConfirm = $state.raw<PendingLiquify>();
  let matching = $state.raw<{ primary: string; ids: string[] }>();
  let lastGroups = $state.raw<CopyGroup[]>();
  let copiedRetouchScale = $state<number>();
  let contextMenu: HTMLDivElement;
  let contextCopy: HTMLButtonElement;
  const copyTool = "batch.copy.paste";
  const syncTool = "batch.sync.settings";
  const matchTool = "batch.match.exposure";
  const offlineReason = $derived(offline ? "library.status.offline.disabled_reason" : undefined);

  onMount(store.connect);

  export function enabled(action: string) {
    if (store.busy || dialog || liquifyConfirm || matching) return false;
    if (action === "edit.copy_settings") return !!selection.primary;
    if (offline) return false;
    if (action === "edit.paste_settings") return !!store.copiedGroups && selection.ids.size > 0;
    return !!selection.primary && selection.ids.size > 1;
  }

  export function run(action: string) {
    if (!enabled(action)) return;
    if (action === "edit.paste_settings") {
      const targets = [...selection.ids];
      if (store.copiedGroups?.includes("liquify")) {
        void requestPasteLiquify(targets, copiedRetouchScale);
        return;
      }
      return store.paste(targets, copiedRetouchScale);
    }
    const source = selection.primary;
    if (!source) return;
    dialog = {
      mode: action === "edit.sync" ? "sync" : "copy",
      source,
      targets: [...selection.ids].filter((id) => id !== source),
      initial: initialGroups(lastGroups ?? settings.value?.batch?.copy_groups_last),
    };
  }

  async function requestPasteLiquify(targets: string[], retouchScale?: number) {
    const summary = await store.previewPasteLiquify(targets, retouchScale);
    if (summary) liquifyConfirm = { mode: "paste", targets, retouchScale, ...summary };
  }

  function confirmLiquify() {
    if (!liquifyConfirm || offline) return;
    const pending = liquifyConfirm;
    liquifyConfirm = undefined;
    if (pending.mode === "sync") {
      void store.sync(pending.source, pending.targets, pending.groups, pending.retouchScale, true);
    } else {
      void store.paste(pending.targets, pending.retouchScale, true);
    }
  }

  function openMatch() {
    if (!enabled("edit.sync") || !selection.primary) return;
    matching = { primary: selection.primary, ids: [...selection.ids] };
  }

  function match(reference: string, exposure: boolean, wb: boolean) {
    if (!matching || offline) return;
    const targets = matching.ids.filter((id) => id !== reference);
    matching = undefined;
    void store.match(reference, targets, exposure, wb);
  }

  export async function openContext(x: number, y: number) {
    await tick();
    if (!enabled("edit.copy_settings")) return;
    contextMenu.showPopover();
    contextMenu.style.left = `${Math.max(0, Math.min(x, innerWidth - contextMenu.offsetWidth))}px`;
    contextMenu.style.top = `${Math.max(0, Math.min(y, innerHeight - contextMenu.offsetHeight))}px`;
    contextCopy.focus();
  }

  export function undo() {
    return offline || dialog || liquifyConfirm || matching ? false : store.undo();
  }

  export function metadataEdited() {
    store.metadataEdited();
  }

  async function confirm(groups: CopyGroup[], retouchScale?: number) {
    if (!dialog) return 0;
    const { mode, source, targets } = dialog;
    if (mode === "sync") {
      if (offline) return 0;
      dialog = undefined;
      if (groups.includes("liquify")) {
        const summary = await store.previewSyncLiquify(source, targets, groups, retouchScale);
        if (summary) liquifyConfirm = { mode: "sync", source, targets, groups, retouchScale, ...summary };
        return 0;
      }
      await store.sync(source, targets, groups, retouchScale);
      return 0;
    }
    try {
      const result = await store.copy(source, groups);
      lastGroups = result.groups;
      copiedRetouchScale = result.groups.includes("retouch") ? retouchScale : undefined;
      if (!result.skippedMasks) {
        dialog = undefined;
        toasts.show({ messageKey: "common.batch.dialog.copied", severity: "info" });
      }
      return result.skippedMasks;
    } catch (e) {
      dialog = undefined;
      fail(e);
      return 0;
    }
  }
</script>

<button type="button" data-help-key={copyTool} {@attach (node) => help(node, copyTool).destroy}
  aria-disabled={!enabled("edit.copy_settings")} onclick={() => run("edit.copy_settings")}>
  {t("common.menu.edit.copy_settings")}
</button>
<button type="button" data-help-key={copyTool} {@attach (node) => help(node, { key: copyTool, disabledReasonKey: offlineReason }).destroy}
  aria-disabled={!enabled("edit.paste_settings")} onclick={() => run("edit.paste_settings")}>
  {t("common.menu.edit.paste_settings")}
</button>
<button type="button" data-help-key={syncTool} {@attach (node) => help(node, { key: syncTool, disabledReasonKey: offlineReason }).destroy}
  aria-disabled={!enabled("edit.sync")} onclick={() => run("edit.sync")}>
  {t("batch.sync.settings.label")}
</button>
<button type="button" data-help-key={matchTool} {@attach (node) => help(node, { key: matchTool, disabledReasonKey: offlineReason }).destroy}
  aria-disabled={!enabled("edit.sync")} onclick={openMatch}>
  {t("common.batch.dialog.match_title")}
</button>

<div class="context" popover="auto" bind:this={contextMenu}>
  <button type="button" data-help-key={copyTool} {@attach (node) => help(node, copyTool).destroy} bind:this={contextCopy}
    onclick={() => { contextMenu.hidePopover(); run("edit.copy_settings"); }}>
    {t("common.menu.edit.copy_settings")}
  </button>
</div>

{#if dialog}
  <CopyGroupsDialog mode={dialog.mode} initial={dialog.initial} targets={dialog.targets.length} busy={store.busy}
    onconfirm={confirm} onclose={() => (dialog = undefined)} />
{/if}
{#if liquifyConfirm}
  {#await import("../batch/LiquifyConfirm.svelte") then { default: LiquifyConfirm }}
    <LiquifyConfirm
      images={liquifyConfirm.images}
      faces={liquifyConfirm.faces}
      level={liquifyConfirm.level}
      busy={store.busy}
      onconfirm={confirmLiquify}
      oncancel={() => (liquifyConfirm = undefined)}
    />
  {/await}
{/if}
{#if matching}
  <MatchDialog primary={matching.primary} ids={matching.ids} {nameOf} onconfirm={match}
    onclose={() => (matching = undefined)} />
{/if}
<SyncReportToast report={store.report} busy={store.busy} {nameOf}
  undo={!offline && store.undoOffer ? () => void store.undo(store.undoOffer) : undefined} dismiss={store.dismiss} />

<style>
  button[aria-disabled="true"] { opacity: 0.5; }
  .context {
    position: fixed;
    inset: auto;
    margin: 0;
    padding: var(--sp-1);
    color: var(--text-primary);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
  }
</style>
