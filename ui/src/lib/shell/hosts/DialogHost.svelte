<script module lang="ts">
  import { tick } from "svelte";
  import type { Params } from "../../i18n";

  export interface DialogSpec {
    titleKey: string;
    bodyKey: string;
    params?: Params;
    primaryKey: string;
    cancelKey?: string;
    danger?: boolean;
  }

  let queue = $state.raw<{ id: number; spec: DialogSpec; resolve: (ok: boolean) => void }[]>([]);
  let nextId = 0;
  let opener: Element | null = null;

  export const dialogs = {
    confirm(spec: DialogSpec): Promise<boolean> {
      if (!queue.length) opener = document.activeElement;
      return new Promise((resolve) => (queue = [...queue, { id: nextId++, spec, resolve }]));
    },
  };

  async function answer(ok: boolean) {
    const [head, ...rest] = queue;
    queue = rest;
    head?.resolve(ok);
    if (rest.length) return;
    await tick();
    if (opener instanceof HTMLElement) opener.focus();
  }

  // Keys stay inside the dialog so shell shortcuts (F6, ...) cannot act behind it.
  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      void answer(false);
    } else if (event.key === "Tab") {
      event.preventDefault();
      const all = [...event.currentTarget.querySelectorAll("button")];
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      all.at((at + (event.shiftKey ? -1 : 1)) % all.length)?.focus();
    }
  }

  // A destructive action must not be the one Enter triggers by default.
  function initialFocus(node: HTMLElement, danger: boolean | undefined) {
    const all = node.querySelectorAll("button");
    all[danger ? all.length - 1 : 0].focus();
  }
</script>

<script lang="ts">
  import { t } from "../../i18n";
</script>

{#if queue[0]}
  {#key queue[0].id}
    {@const spec = queue[0].spec}
    <!-- preventDefault: clicking outside the buttons must not move focus out of the dialog. -->
    <div class="backdrop" role="presentation" onmousedown={(e) => e.preventDefault()}>
      <div
        class="dialog"
        role="alertdialog"
        tabindex="-1"
        aria-modal="true"
        aria-labelledby="dialog-title"
        aria-describedby="dialog-body"
        {onkeydown}
        use:initialFocus={spec.danger}
      >
        <h2 id="dialog-title">{t(spec.titleKey, spec.params)}</h2>
        <p id="dialog-body">{t(spec.bodyKey, spec.params)}</p>
        <div class="actions">
          <button
            type="button"
            class:danger={spec.danger}
            data-help-key={spec.primaryKey}
            onclick={() => answer(true)}>{t(spec.primaryKey)}</button
          >
          {#if spec.cancelKey}
            <button type="button" data-help-key={spec.cancelKey} onclick={() => answer(false)}
              >{t(spec.cancelKey)}</button
            >
          {/if}
        </div>
      </div>
    </div>
  {/key}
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
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  .danger {
    color: var(--danger);
  }
</style>
