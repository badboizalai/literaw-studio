<script module lang="ts">
  import type { MaskAiTask } from "../../ipc/bindings";

  export type SceneButtonTask = Exclude<MaskAiTask, "face_parts">;

  export interface AiMaskCreated {
    maskId: string;
    task: SceneButtonTask;
    suggestion: boolean;
    lowConfidence: boolean;
  }
</script>

<script lang="ts">
  import { fromAction } from "svelte/attachments";
  import { help, type HelpParams } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import type { MessageKey, ToolKey } from "../../i18n/keys.gen";
  import {
    commands,
    events,
    type IpcError,
    type MaskAiOptions_Deserialize,
    type MaskAiReady,
    type ParsingCapabilityInfo_Serialize,
  } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";

  interface AiButtonSpec {
    id: string;
    task: SceneButtonTask;
    key: ToolKey;
    options: MaskAiOptions_Deserialize | null;
    needsSegmenter: boolean;
  }

  interface AiMaskJobSummary {
    kind: string;
    sessionId?: string;
    maskId?: string;
    task?: string;
    classes?: string[];
    lowConfidence?: boolean;
    suggestion?: boolean;
    regenerated?: boolean;
  }

  interface PoliteNotice {
    key: MessageKey;
    detailKey?: MessageKey;
  }

  const BUTTONS: readonly AiButtonSpec[] = [
    { id: "subject", task: "subject", key: "edit.mask.subject", options: null, needsSegmenter: false },
    { id: "sky", task: "sky", key: "edit.mask.sky", options: null, needsSegmenter: false },
    { id: "background", task: "background", key: "edit.mask.background", options: null, needsSegmenter: false },
    { id: "person_all", task: "person", key: "edit.mask.person_all", options: { classes: ["person"] }, needsSegmenter: true },
  ];

  let { sessionId, disabled = false, oncreated }: {
    sessionId: string;
    disabled?: boolean;
    oncreated?: (created: AiMaskCreated) => void;
  } = $props();

  let capability = $state.raw<ParsingCapabilityInfo_Serialize>();
  let pendingTask = $state<SceneButtonTask | null>(null);
  let pendingJobId = $state<string | null>(null);
  let status = $state.raw<PoliteNotice>();
  let error = $state.raw<IpcError>();

  const segmenterAvailable = $derived(
    capability === undefined || capability.capability === "full" || capability.capability === "reduced",
  );
  const busy = $derived(disabled || pendingTask !== null);
  const pendingKey = $derived<ToolKey>(
    BUTTONS.find((item) => item.task === pendingTask)?.key ?? "edit.mask.subject",
  );

  type Completion =
    | { summary: AiMaskJobSummary }
    | { error: IpcError }
    | { cancelled: true };

  // Plain non-reactive buffers for in-flight job correlation outside template state.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  const early = new Map<string, Completion>();
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  const announcedRegen = new Set<string>();
  let activeRun = 0;

  function isLocked(spec: AiButtonSpec): boolean {
    return spec.needsSegmenter && !segmenterAvailable;
  }

  function applyResult(
    task: SceneButtonTask,
    result: Pick<MaskAiReady, "maskId" | "classes" | "lowConfidence" | "suggestion">,
  ) {
    error = undefined;
    if (result.maskId) {
      oncreated?.({
        maskId: result.maskId,
        task,
        suggestion: result.suggestion,
        lowConfidence: result.lowConfidence,
      });
    }
    if (task === "sky" && result.lowConfidence) {
      status = { key: "common.mask.sky_none" };
    } else if ((task === "subject" || task === "background") && result.lowConfidence && result.classes.length === 0) {
      status = { key: "common.mask.subject_none" };
    } else if (result.suggestion && result.lowConfidence) {
      status = { key: "common.mask.ai_suggestion", detailKey: "common.mask.ai_low_confidence" };
    } else if (result.suggestion) {
      status = { key: "common.mask.ai_suggestion" };
    } else if (result.lowConfidence) {
      status = { key: "common.mask.ai_low_confidence" };
    } else {
      status = undefined;
    }
  }

  function applyError(ipc: IpcError) {
    const reason = ipc.params?.reason;
    if (ipc.code === "E_NO_FACE" || (ipc.code === "E_AI_FAILED" && reason === "empty_subject")) {
      error = undefined;
      status = { key: "common.mask.subject_none" };
      return;
    }
    if (ipc.code === "E_AI_FAILED" && (reason === "license_gate" || reason === "revoked")) {
      error = undefined;
      status = { key: "common.mask.ai_unavailable" };
      return;
    }
    status = undefined;
    error = ipc;
  }

  function finishPending(completion: Completion) {
    const task = pendingTask;
    pendingTask = null;
    pendingJobId = null;
    if ("cancelled" in completion) {
      status = undefined;
      error = undefined;
      return;
    }
    if ("error" in completion) {
      applyError(completion.error);
      return;
    }
    const { summary } = completion;
    if (task) {
      applyResult(task, {
        maskId: summary.maskId ?? "",
        classes: Array.isArray(summary.classes) ? summary.classes : [],
        lowConfidence: Boolean(summary.lowConfidence),
        suggestion: Boolean(summary.suggestion),
      });
    }
  }

  $effect(() => {
    const id = sessionId;
    let alive = true;
    early.clear();
    announcedRegen.clear();
    pendingTask = null;
    pendingJobId = null;
    status = undefined;
    error = undefined;

    void commands.aiParsingCapability().then(
      (res) => {
        if (alive && res.status === "ok") capability = res.data;
      },
      () => {},
    );

    const stops: Promise<() => void>[] = [
      events.jobDone.listen(({ payload }) => {
        if (!alive) return;
        const summary = payload.summary as AiMaskJobSummary | null | undefined;
        if (!summary || summary.kind !== "ai.mask") return;
        if (summary.sessionId && summary.sessionId !== id) return;
        if (pendingJobId && payload.jobId === pendingJobId) {
          finishPending({ summary });
          return;
        }
        if (pendingTask && !pendingJobId) {
          early.set(payload.jobId, { summary });
          return;
        }
        if (summary.regenerated) {
          const regenKey = `${id}:${summary.maskId ?? payload.jobId}`;
          if (!announcedRegen.has(regenKey)) {
            announcedRegen.add(regenKey);
            error = undefined;
            status = { key: "common.mask.ai_regenerated" };
          }
        }
      }).catch(() => () => {}),
      events.jobFailed.listen(({ payload }) => {
        if (!alive) return;
        if (pendingJobId && payload.jobId === pendingJobId) {
          finishPending({ error: payload.error });
        } else if (pendingTask && !pendingJobId) {
          early.set(payload.jobId, { error: payload.error });
        }
      }).catch(() => () => {}),
      events.jobCancelled.listen(({ payload }) => {
        if (!alive) return;
        if (pendingJobId && payload.jobId === pendingJobId) {
          finishPending({ cancelled: true });
        } else if (pendingTask && !pendingJobId) {
          early.set(payload.jobId, { cancelled: true });
        }
      }).catch(() => () => {}),
    ];

    return () => {
      alive = false;
      activeRun += 1;
      early.clear();
      for (const subscription of stops) void subscription.then((off) => off(), () => {});
    };
  });

  async function trigger(spec: AiButtonSpec) {
    if (isLocked(spec)) {
      error = undefined;
      status = { key: "common.mask.ai_unavailable" };
      return;
    }
    if (busy || !sessionId) return;
    const run = ++activeRun;
    const id = sessionId;
    error = undefined;
    status = { key: "common.mask.ai_pending" };
    pendingTask = spec.task;
    pendingJobId = null;
    early.clear();

    try {
      const response = await unwrap(commands.maskAiGenerate(id, spec.task, spec.options));
      if (run !== activeRun || id !== sessionId) return;
      if ("jobId" in response) {
        pendingJobId = response.jobId;
        const buffered = early.get(response.jobId);
        early.clear();
        if (buffered) finishPending(buffered);
      } else {
        pendingTask = null;
        pendingJobId = null;
        applyResult(spec.task, response);
      }
    } catch (cause) {
      if (run !== activeRun || id !== sessionId) return;
      pendingTask = null;
      pendingJobId = null;
      applyError(cause instanceof LiteRawError ? cause.ipc : normalizeError(cause));
    }
  }

  async function cancelPending() {
    if (!pendingJobId) return;
    try {
      await unwrap(commands.jobCancel(pendingJobId));
    } catch (cause) {
      applyError(cause instanceof LiteRawError ? cause.ipc : normalizeError(cause));
    }
  }
</script>

<div class="ai-mask-buttons">
  <div class="ai-mask-actions">
    {#each BUTTONS as item (item.id)}
      <button
        type="button"
        aria-disabled={isLocked(item) || busy ? "true" : undefined}
        data-help-key={item.key}
        {@attach fromAction(help, (): HelpParams => item.key)}
        onclick={() => void trigger(item)}
      >
        {tTool(item.key, "label")}
      </button>
    {/each}
    {#if pendingJobId}
      <button
        type="button"
        data-help-key={pendingKey}
        {@attach fromAction(help, (): HelpParams => pendingKey)}
        onclick={() => void cancelPending()}
      >
        {t("common.button.cancel")}
      </button>
    {/if}
  </div>

  <div role="status" aria-live="polite" class="ai-mask-status">
    {#if status}
      <span>{t(status.key)}</span>
      {#if status.detailKey}
        <span> {t(status.detailKey)}</span>
      {/if}
    {/if}
  </div>

  {#if error}
    <p role="alert">{t(error.messageKey, error.params ?? undefined)}</p>
  {/if}
</div>
