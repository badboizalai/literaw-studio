<!-- Consent dialog for `ai://model-required`: nothing is downloaded before "Tải về" (REQ-M02-06). -->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import meta from "../../../../locales/_meta.json";
  import { locale, t } from "../i18n";
  import { formatBytes } from "../i18n/format";
  import { commands, events, type AiModelRequired } from "../ipc/bindings";
  import { LiteRawError, unwrap } from "../ipc/client";
  import { showIpcError } from "../shell/hosts/showIpcError";

  /** `pickFile` opens the native file dialog; the core only accepts a path chosen there. */
  let { pickFile }: { pickFile: () => Promise<string | null> } = $props();

  let queue = $state.raw<AiModelRequired[]>([]);
  let jobId: string | undefined;
  let busy = $state(false);
  let progress = $state<number>();
  let opener: Element | null = null;

  const model = $derived(queue[0]);
  const intl = $derived(meta[locale.current as keyof typeof meta].intl);
  const licenses = $derived(
    (["code", "weights", "dataset"] as const).map((kind) => [kind, model?.license[kind]] as const),
  );

  function reset() {
    jobId = undefined;
    busy = false;
    progress = undefined;
  }

  async function close(modelId: string) {
    if (!queue.some((m) => m.modelId === modelId)) return;
    if (model?.modelId === modelId) reset();
    queue = queue.filter((m) => m.modelId !== modelId);
    if (queue.length) return;
    await tick();
    if (opener instanceof HTMLElement) opener.focus();
  }

  function report(e: unknown) {
    if (e instanceof LiteRawError) showIpcError(e.ipc);
    else console.warn(e);
  }

  async function download() {
    const request = model;
    if (!request || busy) return;
    busy = true;
    try {
      const id = await unwrap(commands.aiModelDownload(request.modelId));
      // Cancelled while the command was in flight: stop the job that just started.
      if (model !== request) await unwrap(commands.jobCancel(id));
      else jobId = id;
    } catch (e) {
      if (model === request) reset();
      report(e);
    }
  }

  function cancel() {
    if (!model) return;
    if (jobId) unwrap(commands.jobCancel(jobId)).catch(report);
    void close(model.modelId);
  }

  async function importOffline() {
    try {
      const path = await pickFile();
      if (path === null) return;
      const { modelIds } = await unwrap(commands.aiModelImportOffline(path));
      for (const id of modelIds) await close(id);
    } catch (e) {
      report(e);
    }
  }

  // Keys stay inside the dialog so shell shortcuts cannot act behind it (as DialogHost).
  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      cancel();
    } else if (event.key === "Tab") {
      event.preventDefault();
      const all = [...event.currentTarget.querySelectorAll("button")];
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      all.at((at + (event.shiftKey ? -1 : 1)) % all.length)?.focus();
    }
  }

  // Cancel, never Download: Enter must not start a download by accident.
  const initialFocus = (node: HTMLButtonElement) => node.focus();

  onMount(() => {
    const unlisten = [
      events.aiModelRequired.listen(({ payload }) => {
        if (!queue.length) opener = document.activeElement;
        if (!queue.some((m) => m.modelId === payload.modelId)) queue = [...queue, payload];
      }),
      events.aiModelReady.listen(({ payload }) => close(payload.modelId)),
      events.jobProgress.listen(({ payload: p }) => {
        if (busy && p.kind === "download" && p.current === model?.modelId && p.total > 0)
          progress = Math.floor((p.done / p.total) * 100);
      }),
      events.jobCancelled.listen(({ payload }) => {
        if (payload.jobId === jobId) reset();
      }),
      events.jobFailed.listen(({ payload }) => {
        if (payload.jobId !== jobId) return;
        reset();
        showIpcError(payload.error);
      }),
    ].map((listener) => listener.catch(console.warn));
    return () => {
      for (const u of unlisten) void u.then((stop) => stop?.()).catch(console.warn);
    };
  });
</script>

{#if model}
  {#key model.modelId}
    <!-- preventDefault: clicking outside the buttons must not move focus out of the dialog. -->
    <div class="backdrop" role="presentation" onmousedown={(e) => e.preventDefault()}>
      <div
        class="dialog"
        role="dialog"
        tabindex="-1"
        aria-modal="true"
        aria-labelledby="model-dialog-title"
        aria-describedby="model-dialog-privacy"
        {onkeydown}
      >
        <h2 id="model-dialog-title">{t("common.dialog.model_download.title")}</h2>
        <p>{t("common.dialog.model_download.body")}</p>
        <p><strong>{model.modelId}</strong></p>
        <p>{t("common.dialog.model_download.size", { size: formatBytes(model.sizeBytes, intl) })}</p>
        <p>{t("common.dialog.model_download.license")}</p>
        <dl>
          {#each licenses as [kind, id] (kind)}
            <dt>{t(`common.dialog.model_download.license_${kind}`)}</dt>
            <dd>{id ?? "—"}</dd>
          {/each}
        </dl>
        {#if model.attribution}<p>{model.attribution}</p>{/if}
        <p id="model-dialog-privacy">{t("common.dialog.model_download.privacy")}</p>
        {#if model.offline}<p role="alert">{t("common.error.network_off")}</p>{/if}
        {#if busy}
          <div
            class="progress"
            role="progressbar"
            aria-labelledby="model-dialog-title"
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={progress}
          >
            <span style:width="{progress ?? 0}%"></span>
          </div>
        {/if}
        <div class="actions">
          {#if !model.offline}
            <!-- aria-disabled, not disabled: the button keeps focus while the job runs. -->
            <button
              type="button"
              aria-disabled={busy}
              data-help-key="common.dialog.model_download.download"
              onclick={download}>{t("common.dialog.model_download.download")}</button
            >
          {/if}
          <button
            type="button"
            data-help-key="common.dialog.model_download.import_offline"
            onclick={importOffline}>{t("common.dialog.model_download.import_offline")}</button
          >
          <button
            type="button"
            data-help-key="common.dialog.model_download.cancel"
            use:initialFocus
            onclick={cancel}>{t("common.dialog.model_download.cancel")}</button
          >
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
    z-index: 80; /* below toasts (90): download errors stay readable */
  }
  .dialog {
    max-width: 28rem;
    padding: var(--sp-5);
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
  }
  h2 {
    margin-top: 0;
    font-size: var(--fs-xl);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--sp-1) var(--sp-3);
  }
  dt {
    color: var(--text-secondary);
  }
  dd {
    margin: 0;
  }
  .progress {
    height: 6px;
    margin-bottom: var(--sp-3);
    border: 1px solid var(--text-secondary);
  }
  .progress span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  button[aria-disabled="true"] {
    opacity: 0.5;
  }
</style>
