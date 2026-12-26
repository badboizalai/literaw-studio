<script lang="ts">
  import { t } from "../i18n";
  import { commands, type DiagnosticsItem_Serialize, type IpcError_Serialize } from "../ipc/bindings";

  interface Props {
    open: boolean;
    destDir?: string;
    pickDir?: () => Promise<string | null>;
    onClose?: () => void;
  }

  let { open, destDir = "", pickDir, onClose }: Props = $props();

  let includeMinidump = $state(false);
  let items = $state.raw<DiagnosticsItem_Serialize[]>([]);
  let selectedPath = $state<string | null>(null);
  let busy = $state(false);
  let savedPath = $state<string | null>(null);
  let error = $state.raw<IpcError_Serialize | null>(null);
  let closeBtn = $state<HTMLButtonElement | null>(null);

  let selectedItem = $derived(items.find((item) => item.pathInZip === selectedPath) ?? items[0] ?? null);

  $effect(() => {
    if (!open) return;
    let cancelled = false;
    const withMinidump = includeMinidump;
    void commands
      .appDiagnosticsPreview(withMinidump)
      .then((res) => {
        if (cancelled) return;
        const list = res.status === "ok" ? res.data : [];
        items = list;
        if (!list.some((item) => item.pathInZip === selectedPath)) {
          selectedPath = list[0]?.pathInZip ?? null;
        }
      })
      .catch(() => {
        if (!cancelled) items = [];
      });
    return () => {
      cancelled = true;
    };
  });

  async function createBundle() {
    if (busy) return;
    const targetDir = pickDir ? await pickDir() : destDir;
    if (!targetDir) return;
    busy = true;
    savedPath = null;
    error = null;
    try {
      const res = await commands.appDiagnosticsCreate(targetDir, includeMinidump);
      if (res.status === "ok") savedPath = res.data;
      else error = res.error;
    } finally {
      busy = false;
    }
  }

  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      onClose?.();
    } else if (event.key === "Tab") {
      event.preventDefault();
      const focusable = [
        ...event.currentTarget.querySelectorAll<HTMLElement>("button:not([disabled]), input:not([disabled])"),
      ];
      if (!focusable.length) return;
      const at = focusable.indexOf(document.activeElement as HTMLElement);
      focusable.at((at + (event.shiftKey ? -1 : 1)) % focusable.length)?.focus();
    }
  }

  function initialFocus(node: HTMLElement) {
    (closeBtn ?? node.querySelector<HTMLElement>("button"))?.focus();
  }
</script>

{#if open}
  <div class="backdrop" role="presentation" onmousedown={(e) => e.preventDefault()}>
    <div
      class="dialog"
      role="dialog"
      tabindex="-1"
      aria-modal="true"
      aria-labelledby="diagnostics-dialog-title"
      aria-describedby="diagnostics-dialog-preview"
      {onkeydown}
      {@attach initialFocus}
    >
      <h2 id="diagnostics-dialog-title">{t("common.diagnostics.title")}</h2>
      <p id="diagnostics-dialog-preview">{t("common.diagnostics.preview")}</p>

      <ul class="file-list">
        {#each items as item (item.pathInZip)}
          <li>
            <button
              type="button"
              data-help-key="common.diagnostics.preview"
              class={{ selected: selectedItem?.pathInZip === item.pathInZip }}
              onclick={() => (selectedPath = item.pathInZip)}
            >
              <span>{item.pathInZip}</span>
              <span>{item.bytes}</span>
            </button>
          </li>
        {/each}
      </ul>

      {#if selectedItem?.textPreview}
        <pre class="preview-box">{selectedItem.textPreview}</pre>
      {/if}

      <label class="minidump-option">
        <input type="checkbox" data-help-key="common.diagnostics.minidump_toggle" bind:checked={includeMinidump} />
        <span>{t("common.diagnostics.include_minidump")}</span>
      </label>

      {#if includeMinidump}
        <p class="warning" role="note">{t("common.diagnostics.include_minidump_warning")}</p>
      {/if}

      {#if savedPath}
        <p class="saved" role="status">{t("common.diagnostics.saved")}</p>
      {/if}

      {#if error}
        <p role="alert">{t(error.messageKey, error.params ?? undefined)}</p>
      {/if}

      <div class="actions">
        <button
          type="button"
          data-help-key="common.diagnostics.create_button"
          disabled={busy}
          onclick={createBundle}
        >
          {t("common.diagnostics.create_button.label")}
        </button>
        <button type="button" class="primary" data-help-key="common.button.close" bind:this={closeBtn} onclick={() => onClose?.()}>
          {t("common.button.close")}
        </button>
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
    width: min(40rem, 92vw);
    padding: var(--sp-5);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
  }
  h2 {
    margin-top: 0;
    font-size: var(--fs-xl);
  }
  .file-list {
    list-style: none;
    margin: var(--sp-3) 0;
    padding: 0;
    max-height: 12rem;
    overflow: auto;
  }
  .file-list button {
    width: 100%;
    display: flex;
    justify-content: space-between;
    text-align: left;
  }
  .preview-box {
    max-height: 10rem;
    overflow: auto;
    padding: var(--sp-2);
    border: 1px solid var(--border);
  }
  .minidump-option {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
  }
  .warning {
    margin-top: var(--sp-2);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
  }
</style>
