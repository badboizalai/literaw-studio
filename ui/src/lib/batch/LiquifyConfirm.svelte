<script lang="ts">
  import { onMount } from "svelte";
  import { help } from "../help/help.action";
  import { t } from "../i18n";

  let { images, faces, level, busy = false, onconfirm, oncancel }: {
    images: number;
    faces: number;
    level: number;
    busy?: boolean;
    onconfirm: () => void;
    oncancel: () => void;
  } = $props();

  let panel: HTMLDialogElement;
  const uid = $props.id();
  const titleId = `${uid}-title`;
  const bodyId = `${uid}-body`;
  const tool = "batch.group.liquify";
  const counts = $derived(t("common.batch.liquify_confirm.counts", { images, faces }));

  onMount(() => {
    panel.showModal();
    return () => panel.close();
  });
</script>

<dialog
  bind:this={panel}
  aria-labelledby={titleId}
  aria-describedby={bodyId}
  oncancel={(event) => {
    event.preventDefault();
    if (!busy) oncancel();
  }}
  onkeydown={(event) => event.stopPropagation()}
>
  <h2 id={titleId}>{t("common.batch.liquify_confirm.title")}</h2>
  <p class="counts">{counts}</p>
  <p id={bodyId}>
    {#if images > 0}
      {t("common.batch.liquify_confirm.body", { level })}
    {:else}
      {t("common.batch.liquify_confirm.empty")}
    {/if}
  </p>
  <footer>
    <button
      type="button"
      disabled={busy}
      data-help-key={tool}
      {@attach (node) => help(node, tool).destroy}
      onclick={oncancel}
    >
      {t("common.button.cancel")}
    </button>
    <button
      type="button"
      disabled={busy}
      data-help-key={tool}
      {@attach (node) => help(node, tool).destroy}
      onclick={onconfirm}
    >
      {t("common.batch.liquify_confirm.confirm")}
    </button>
  </footer>
</dialog>

<style>
  dialog {
    max-width: min(32rem, 90vw);
    color: var(--text-primary);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
  }
  dialog::backdrop { background: rgb(0 0 0 / 60%); }
  .counts {
    font-weight: 600;
    margin-block: var(--sp-2);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    padding-top: var(--sp-4);
  }
</style>
