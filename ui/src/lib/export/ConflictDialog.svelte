<script lang="ts">
  import { help } from "../help/help.action";
  import { t } from "../i18n";
  import { trapTab } from "./ExportDialog.svelte";

  interface Props {
    /** `candidateName` of `exp_pending_prompt`. */
    name: string;
    /** Arguments of `exp_resolve_conflict` (T-P12-12). */
    onresolve: (choice: "rename" | "skip" | "overwrite", applyAll: boolean) => void;
  }
  let { name, onresolve }: Props = $props();

  let applyAll = $state(false);

  // The job is paused until there is an answer, so Escape does not close the prompt.
  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation();
    if (event.key === "Tab") trapTab(event);
  }
  const focus = (node: HTMLElement) => node.focus();
</script>

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && e.preventDefault()}>
  <div
    class="dialog"
    role="alertdialog"
    tabindex="-1"
    aria-modal="true"
    aria-labelledby="conflict-title"
    aria-describedby="conflict-body"
    {onkeydown}
  >
    <h2 id="conflict-title">{t("common.export.conflict.title")}</h2>
    <p id="conflict-body">{t("common.export.conflict.body", { name })}</p>
    <label>
      <input type="checkbox" bind:checked={applyAll} data-help-key="export.file.overwrite" />
      {t("common.export.conflict.apply_all")}
    </label>
    <div class="actions">
      <button type="button" use:focus use:help={"export.file.overwrite"} onclick={() => onresolve("rename", applyAll)}
        >{t("common.export.conflict.rename")}</button
      >
      <button type="button" use:help={"export.file.overwrite"} onclick={() => onresolve("skip", applyAll)}
        >{t("common.export.conflict.skip")}</button
      >
      <button
        type="button"
        class="danger"
        use:help={"export.file.overwrite"}
        onclick={() => onresolve("overwrite", applyAll)}>{t("common.export.conflict.overwrite")}</button
      >
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.5);
    z-index: 100;
  }
  .dialog {
    max-width: 28rem;
    padding: var(--sp-5);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
  }
  h2 {
    margin-top: 0;
    font-size: var(--fs-xl);
  }
  #conflict-body {
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
  }
  .danger {
    color: var(--danger);
  }
</style>
