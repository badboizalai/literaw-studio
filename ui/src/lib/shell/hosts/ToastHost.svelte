<script module lang="ts">
  import type { Params } from "../../i18n";

  export interface ToastSpec {
    messageKey: string;
    params?: Params;
    severity: "info" | "warning" | "error" | "fatal";
    undo?: () => void;
  }

  const MAX_VISIBLE = 3;
  const AUTO_CLOSE_MS = 3000;

  let queue = $state.raw<(ToastSpec & { id: number })[]>([]);
  let nextId = 0;

  export const toasts = {
    show(toast: ToastSpec): void {
      queue = [...queue, { ...toast, id: nextId++ }];
    },
    clear(): void {
      queue = [];
    },
  };

  const dismiss = (id: number) => (queue = queue.filter((q) => q.id !== id));

  // The timer starts when the toast is mounted, so queued toasts get their full 3 s.
  function autoClose(_node: HTMLElement, toast: ToastSpec & { id: number }) {
    if (toast.severity === "error" || toast.severity === "fatal") return;
    const timer = setTimeout(() => dismiss(toast.id), AUTO_CLOSE_MS);
    return { destroy: () => clearTimeout(timer) };
  }
</script>

<script lang="ts">
  import { t } from "../../i18n";
</script>

<div class="toasts" role="status">
  {#each queue.slice(0, MAX_VISIBLE) as toast (toast.id)}
    <div class="toast" data-toast data-severity={toast.severity} use:autoClose={toast}>
      <span>{t(toast.messageKey, toast.params)}</span>
      {#if toast.undo}
        <button
          type="button"
          data-help-key="common.menu.edit.undo"
          onclick={() => {
            dismiss(toast.id);
            toast.undo?.();
          }}>{t("common.menu.edit.undo")}</button
        >
      {/if}
      <button type="button" data-help-key="common.button.close" onclick={() => dismiss(toast.id)}
        >{t("common.button.close")}</button
      >
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: var(--sp-4);
    bottom: var(--sp-6);
    display: grid;
    gap: var(--sp-2);
    z-index: 90;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    max-width: 24rem;
    padding: var(--sp-2) var(--sp-3);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
  }
  [data-severity="warning"] {
    border-color: var(--warning);
  }
  [data-severity="error"],
  [data-severity="fatal"] {
    border-color: var(--danger);
  }
</style>
