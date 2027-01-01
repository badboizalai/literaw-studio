<script module lang="ts">
  import type { ShortcutAction } from "../../shell/registry/shortcuts";

  const OVERLAY_KEY = "retouch.face.landmark_overlay";
  const OVERLAY_SHORTCUT = "Shift+KeyL";

  /** Register once with the shell, which supplies the currently mounted face picker. */
  export function landmarkShortcut(picker: () => { toggleOverlay(): void } | undefined): ShortcutAction {
    return {
      actionId: OVERLAY_KEY,
      keys: [OVERLAY_SHORTCUT],
      scope: "retouch",
      toolKey: OVERLAY_KEY,
      enabledWhen: () => picker() !== undefined,
      run: () => picker()?.toggleOverlay(),
    };
  }
</script>

<script lang="ts">
  import { fromAction } from "svelte/attachments";
  import { help, type HelpParams } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import { commands, events, type AnalyzeFacesSummary, type FaceSummaryDto, type IpcError } from "../../ipc/bindings";
  import { normalizeError, unwrap } from "../../ipc/client";
  import { keyParts } from "../../shell/ModuleTabs.svelte";
  import GroupModeToggle from "./GroupModeToggle.svelte";
  import LandmarkOverlay, { type LandmarkViewport } from "./LandmarkOverlay.svelte";

  let { sessionId, viewport, onselect, onface }: {
    sessionId: string;
    viewport?: LandmarkViewport;
    onselect?: (faceId: string | undefined) => void;
    onface?: (face: FaceSummaryDto | undefined) => void;
  } = $props();

  const pickerId = $props.id();
  let groupMode = $state(false);
  let overlay = $state(false);
  let busy = $state(false);
  let result = $state.raw<AnalyzeFacesSummary>();
  let error = $state.raw<IpcError>();
  let selected = $state<string>();
  const faces = $derived(result?.faces ?? []);
  const landmarkIds = $derived(faces.filter((face) => face.landmarksCount > 0).map((face) => face.faceId));
  let stopAnalysis: (() => void) | undefined;

  function select(faceId: string | undefined) {
    selected = faceId;
    onselect?.(faceId);
    onface?.(faces.find((face) => face.faceId === faceId));
  }

  export function toggleOverlay() {
    if (viewport && landmarkIds.length) overlay = !overlay;
  }

  // Each analysis owns its listeners and ignores completions for other sessions/jobs.
  async function analyze() {
    if (busy) return;
    const id = sessionId;
    busy = true;
    error = undefined;
    result = undefined;
    overlay = false;
    select(undefined);

    type Completion = { summary: AnalyzeFacesSummary } | { error: IpcError } | { cancelled: true };
    let current = true;
    let jobId: string | undefined;
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- buffers events during the invoke, outside UI state
    const early = new Map<string, Completion>();
    const stops: Promise<() => void>[] = [];

    const stop = () => {
      current = false;
      early.clear();
      for (const subscription of stops) void subscription.then((off) => off(), () => {});
      if (stopAnalysis === stop) stopAnalysis = undefined;
    };
    stopAnalysis = stop;

    const complete = (completion: Completion) => {
      stop();
      busy = false;
      if ("summary" in completion) result = completion.summary;
      if ("error" in completion) error = completion.error;
    };
    const receive = (finishedId: string, completion: Completion) => {
      if (!current || id !== sessionId) return;
      if (!jobId) early.set(finishedId, completion);
      else if (finishedId === jobId) complete(completion);
    };

    try {
      stops.push(
        events.jobDone.listen(({ payload }) => {
          if (Array.isArray(payload.summary?.faces)) receive(payload.jobId, { summary: payload.summary });
        }),
        events.jobFailed.listen(({ payload }) => receive(payload.jobId, { error: payload.error })),
        events.jobCancelled.listen(({ payload }) => receive(payload.jobId, { cancelled: true })),
      );
      await Promise.all(stops);
      if (!current || id !== sessionId) return;
      const response = await unwrap(commands.retAnalyzeFaces(id, groupMode));
      if (!current || id !== sessionId) return;
      if ("jobId" in response) {
        jobId = response.jobId;
        const completion = early.get(jobId);
        early.clear();
        if (completion) complete(completion);
      } else {
        complete({ summary: response });
      }
    } catch (cause) {
      if (current && id === sessionId) complete({ error: normalizeError(cause) });
    }
  }

  $effect(() => {
    void sessionId;
    return () => {
      stopAnalysis?.();
      result = undefined;
      error = undefined;
      busy = false;
      overlay = false;
      selected = undefined;
    };
  });

  function openGuide() {
    const sourceKey = "retouch.face.analyze";
    const anchor = tTool(sourceKey, "guide_anchor");
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { sourceKey, anchor } }));
  }
</script>

<div class="controls">
  <GroupModeToggle bind:checked={groupMode} disabled={busy} />
  <button type="button" disabled={busy} data-help-key="retouch.face.analyze" {@attach fromAction(help, (): HelpParams => "retouch.face.analyze")} onclick={analyze}>
    {tTool("retouch.face.analyze", "label")}
  </button>
  {#if viewport}
    <button
      type="button"
      disabled={!landmarkIds.length}
      aria-pressed={overlay}
      aria-keyshortcuts="Shift+L"
      data-help-key="retouch.face.landmark_overlay"
      {@attach fromAction(help, (): HelpParams => ({ key: OVERLAY_KEY, shortcut: keyParts(OVERLAY_SHORTCUT) }))}
      onclick={toggleOverlay}
    >{tTool(OVERLAY_KEY, "label")}</button>
  {/if}
  <div role="status" aria-label={tTool("retouch.face.status", "label")}>
    {#if busy}
      {t("common.face.status.analyzing")}
    {:else if error}
      {t(error.messageKey, error.params ?? undefined)}
    {:else if result}
      {faces.length ? t("common.face.status.count", { count: faces.length }) : t("common.face.status.none")}
    {/if}
  </div>
  {#if faces.length}
    <ul role="list" aria-label={tTool("retouch.face.face_picker", "label")}>
      {#each faces as face, i (face.faceId)}
        <li>
          <button
            type="button"
            aria-label={t("common.face.status.item", { index: i + 1, total: faces.length })}
            aria-pressed={selected === face.faceId}
            aria-describedby={face.quality.tooSmall || face.quality.profile ? `${pickerId}-${i}` : undefined}
            data-help-key="retouch.face.face_picker"
            {@attach fromAction(help, (): HelpParams => "retouch.face.face_picker")}
            onclick={() => select(face.faceId)}
          >
            {t("common.face.status.item", { index: i + 1, total: faces.length })}
          </button>
          {#if face.quality.tooSmall || face.quality.profile}
            <span id={`${pickerId}-${i}`}>
              {#if face.quality.tooSmall}{t("common.face.status.too_small")}{/if}
              {#if face.quality.profile}{t("common.face.status.profile")}{/if}
            </span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  <p>{t("common.face.status.privacy")}</p>
  <button type="button" data-help-key="retouch.face.analyze" {@attach fromAction(help, (): HelpParams => "retouch.face.analyze")} onclick={openGuide}>
    {t("common.face.status.guide")}
  </button>
</div>
{#if viewport}
  <LandmarkOverlay {sessionId} faceIds={landmarkIds} enabled={overlay} {viewport} />
{/if}

<style>
  .controls {
    color: var(--text-primary);
    background: var(--bg-panel);
  }
  button {
    color: inherit;
    background: var(--bg-elevated);
    border: 1px solid currentColor;
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
  }
  button[aria-pressed="true"] {
    border-width: 2px;
    font-weight: bold;
  }
  button:focus-visible {
    outline: 2px solid currentColor;
    outline-offset: 2px;
  }
  ul {
    display: grid;
    gap: var(--sp-2);
    padding: 0;
    list-style: none;
  }
  li span {
    display: block;
  }
</style>
