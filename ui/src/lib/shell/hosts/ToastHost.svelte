<script module lang="ts">
  import type { GuideRef } from "../../guide/moduleAnchors";
  import type { MessageKey, ToolKey } from "../../i18n/keys.gen";
  import type { Params } from "../../i18n";

  export interface ToastSpec {
    messageKey: string;
    params?: Params;
    severity: "info" | "warning" | "error" | "fatal";
    undo?: () => void;
    guide?: { anchor: GuideRef; key: ToolKey; hintKey: MessageKey };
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
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";

  let { onguide }: { onguide?: () => void } = $props();
</script>

<div class="toasts" role="status">
  {#each queue.slice(0, MAX_VISIBLE) as toast (toast.id)}
    <div class="toast" data-toast data-severity={toast.severity} use:autoClose={toast}>
      <div>
        <span>{t(toast.messageKey, toast.params)}</span>
        {#if toast.guide}
          <div>{t(toast.guide.hintKey)}</div>
          <a href={`guide://${toast.guide.anchor}`} data-help-key={toast.guide.key}
            {@attach (node) => toast.guide && help(node, toast.guide.key).destroy}
            onclick={(event) => {
              event.preventDefault();
              const guide = toast.guide;
              if (!guide) return;
              onguide?.();
              window.dispatchEvent(new CustomEvent("help:open-guide", {
                detail: { anchor: guide.anchor, sourceKey: guide.key },
              }));
            }}
          >{tTool(toast.guide.key, "label")}</a>
        {/if}
      </div>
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
  a { color: inherit; }
  [data-severity="warning"] {
    border-color: var(--warning);
  }
  [data-severity="error"],
  [data-severity="fatal"] {
    border-color: var(--danger);
  }
</style>
