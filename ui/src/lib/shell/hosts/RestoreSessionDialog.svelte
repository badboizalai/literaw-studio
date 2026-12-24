<script lang="ts">
  import { t } from "../../i18n";
  import { toBasename, type RestoreItem } from "../stores/resync";

  interface Props {
    items: RestoreItem[];
    onReopen: () => void;
    onDismiss: () => void;
  }
  let { items, onReopen, onDismiss }: Props = $props();

  // Keys stay inside the dialog so shell shortcuts (F6, ...) cannot act behind it.
  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      onDismiss();
    } else if (event.key === "Tab") {
      event.preventDefault();
      const all = [...event.currentTarget.querySelectorAll("button")];
      if (!all.length) return;
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      all.at((at + (event.shiftKey ? -1 : 1)) % all.length)?.focus();
    }
  }

  function initialFocus(node: HTMLElement) {
    node.querySelector("button")?.focus();
  }
</script>

{#if items.length > 0}
  <!-- preventDefault: clicking outside the buttons must not move focus out of the dialog. -->
  <div class="backdrop" role="presentation" onmousedown={(e) => e.preventDefault()}>
    <div
      class="dialog"
      role="alertdialog"
      tabindex="-1"
      aria-modal="true"
      aria-labelledby="restore-session-title"
      aria-describedby="restore-session-body"
      {onkeydown}
      {@attach initialFocus}
    >
      <h2 id="restore-session-title">{t("common.shell.restore_session.title")}</h2>
      <p id="restore-session-body">{t("common.shell.restore_session.body")}</p>
      <ul class="files">
        {#each items as item (item.imageId)}
          <li>{toBasename(item.basename)}</li>
        {/each}
      </ul>
      <div class="actions">
        <button
          type="button"
          class="primary"
          data-help-key="common.shell.restore_session.reopen"
          onclick={onReopen}>{t("common.shell.restore_session.reopen")}</button
        >
        <button
          type="button"
          data-help-key="common.shell.restore_session.dismiss"
          onclick={onDismiss}>{t("common.shell.restore_session.dismiss")}</button
        >
      </div>
    </div>
  </div>
{/if}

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
  .files {
    margin: var(--sp-3) 0;
    padding-left: var(--sp-4);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
</style>
