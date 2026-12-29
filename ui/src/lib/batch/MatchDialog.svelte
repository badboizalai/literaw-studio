<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { help } from "../help/help.action";
  import { t } from "../i18n";

  let { primary, ids, nameOf, onconfirm, onclose }: {
    primary: string;
    ids: string[];
    nameOf: (id: string) => string | undefined;
    onconfirm: (reference: string, exposure: boolean, wb: boolean) => void;
    onclose: () => void;
  } = $props();

  let panel: HTMLDialogElement;
  let reference = $state(untrack(() => primary));
  let exposure = $state(true);
  let wb = $state(true);
  const uid = $props.id();
  const tool = "batch.match.exposure";

  onMount(() => {
    panel.showModal();
    return () => panel.close();
  });
</script>

<dialog
  bind:this={panel}
  aria-labelledby={uid}
  oncancel={(event) => {
    event.preventDefault();
    onclose();
  }}
  onkeydown={(event) => event.stopPropagation()}
>
  <h2 id={uid}>{t("common.batch.dialog.match_title")}</h2>
  <p>{t("common.batch.dialog.match_targets", { count: ids.length - 1 })}</p>
  <form onsubmit={(event) => {
    event.preventDefault();
    if (exposure || wb) onconfirm(reference, exposure, wb);
  }}>
    <label>
      {t("batch.match.reference.label")}
      <select bind:value={reference} data-help-key="batch.match.reference" {@attach (node) => help(node, "batch.match.reference").destroy}>
        {#each ids as id, index (id)}
          <option value={id}>{nameOf(id) ?? index + 1}</option>
        {/each}
      </select>
    </label>
    <label>
      <input type="checkbox" bind:checked={exposure} data-help-key="batch.match.use_exposure" {@attach (node) => help(node, "batch.match.use_exposure").destroy} />
      {t("batch.match.use_exposure.label")}
    </label>
    <label>
      <input type="checkbox" bind:checked={wb} data-help-key="batch.match.use_wb" {@attach (node) => help(node, "batch.match.use_wb").destroy} />
      {t("batch.match.use_wb.label")}
    </label>
    <footer>
      <button type="button" data-help-key={tool} {@attach (node) => help(node, tool).destroy} onclick={onclose}>
        {t("common.button.cancel")}
      </button>
      <button type="submit" disabled={!exposure && !wb} data-help-key={tool} {@attach (node) => help(node, tool).destroy}>
        {t("common.button.ok")}
      </button>
    </footer>
  </form>
</dialog>

<style>
  dialog {
    max-width: min(34rem, 90vw);
    color: var(--text-primary);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
  }
  dialog::backdrop { background: rgb(0 0 0 / 60%); }
  form {
    display: grid;
    gap: var(--sp-2);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    padding-top: var(--sp-4);
  }
</style>
