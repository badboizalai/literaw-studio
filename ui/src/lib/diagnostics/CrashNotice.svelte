<script lang="ts">
  import { t } from "../i18n";
  import { commands, type CrashReport } from "../ipc/bindings";

  interface Props {
    reports: CrashReport[];
    crashReportsConsent?: boolean;
    safeMode?: boolean;
    onCreateBundle?: () => void;
    onSend?: (reports: CrashReport[]) => void;
    onDismiss?: () => void;
    onClose?: () => void;
    onExitSafeMode?: () => void;
  }

  let {
    reports,
    crashReportsConsent = false,
    safeMode = false,
    onCreateBundle,
    onSend,
    onDismiss,
    onClose,
    onExitSafeMode,
  }: Props = $props();

  let expanded = $state(false);
  let closeBtn = $state<HTMLButtonElement | null>(null);

  function close() {
    onClose?.();
  }

  async function dismissAll() {
    await Promise.allSettled(reports.map((r) => commands.appCrashDismiss(r.id)));
    onDismiss?.();
    onClose?.();
  }

  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      close();
    } else if (event.key === "Tab") {
      event.preventDefault();
      const focusable = [...event.currentTarget.querySelectorAll<HTMLElement>("button:not([disabled])")];
      if (!focusable.length) return;
      const at = focusable.indexOf(document.activeElement as HTMLElement);
      focusable.at((at + (event.shiftKey ? -1 : 1)) % focusable.length)?.focus();
    }
  }

  function initialFocus(node: HTMLElement) {
    (closeBtn ?? node.querySelector<HTMLElement>("button"))?.focus();
  }
</script>

{#if safeMode}
  <div class="safe-mode-banner" role="status">
    <span>{t("common.safe_mode.banner")}</span>
    {#if onExitSafeMode}
      <button type="button" data-help-key="common.safe_mode.exit" onclick={onExitSafeMode}>{t("common.safe_mode.exit")}</button>
    {/if}
  </div>
{/if}

{#if reports.length > 0}
  <div class="backdrop" role="presentation" onmousedown={(e) => e.preventDefault()}>
    <div
      class="dialog"
      role="alertdialog"
      tabindex="-1"
      aria-modal="true"
      aria-labelledby="crash-notice-title"
      aria-describedby="crash-notice-body"
      {onkeydown}
      {@attach initialFocus}
    >
      <h2 id="crash-notice-title">{t("common.crash.title")}</h2>
      <p id="crash-notice-body">{t("common.crash.body")}</p>

      {#if expanded}
        <ul class="report-list">
          {#each reports as report (report.id)}
            <li>
              <code>{report.id}</code> — {report.kind} ({report.at})
            </li>
          {/each}
        </ul>
      {/if}

      <div class="actions">
        <button type="button" data-help-key="common.crash.view" onclick={() => (expanded = !expanded)}>
          {t("common.crash.view")}
        </button>
        <button
          type="button"
          data-help-key="common.diagnostics.create_button"
          onclick={() => onCreateBundle?.()}
        >
          {t("common.crash.create_bundle")}
        </button>
        {#if crashReportsConsent}
          <button type="button" data-help-key="common.crash.send" onclick={() => onSend?.(reports)}>
            {t("common.crash.send")}
          </button>
        {/if}
        <button type="button" data-help-key="common.crash.dismiss" onclick={dismissAll}>
          {t("common.crash.dismiss")}
        </button>
        <button type="button" class="primary" data-help-key="common.button.close" bind:this={closeBtn} onclick={close}>
          {t("common.button.close")}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .safe-mode-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-4);
    background: var(--bg-elevated);
    border-bottom: 1px solid var(--border);
  }
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.5);
    z-index: 100;
  }
  .dialog {
    max-width: 34rem;
    padding: var(--sp-5);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
  }
  h2 {
    margin-top: 0;
    font-size: var(--fs-xl);
  }
  .report-list {
    margin: var(--sp-3) 0;
    padding-left: var(--sp-4);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
  }
</style>
