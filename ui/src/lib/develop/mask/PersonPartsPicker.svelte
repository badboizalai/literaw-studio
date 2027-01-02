<script lang="ts">
  import { onMount } from "svelte";
  import { fromAction } from "svelte/attachments";
  import { help, type HelpParams } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import type { MessageKey, ToolKey } from "../../i18n/keys.gen";
  import {
    commands,
    events,
    type FaceRef,
    type IpcError,
    type MaskAiReady,
    type MaskAiTask,
    type ParsingCapability,
    type ParsingCapabilityInfo_Serialize,
  } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import AiCapabilityNotice from "./AiCapabilityNotice.svelte";

  interface PartItem {
    id: string;
    toolKey: ToolKey;
    classes: readonly string[];
    scope: "person" | "face_parts";
  }

  interface PartGroup {
    id: string;
    labelKey: MessageKey;
    items: readonly PartItem[];
  }

  const PART_GROUPS: readonly PartGroup[] = [
    {
      id: "skin_body",
      labelKey: "common.mask.group_skin_body",
      items: [
        { id: "face_skin", toolKey: "edit.mask.person_face_skin", classes: ["face_skin"], scope: "face_parts" },
        { id: "body_skin", toolKey: "edit.mask.person_body_skin", classes: ["body_skin"], scope: "person" },
        { id: "skin_all", toolKey: "edit.mask.person_skin", classes: ["skin_all"], scope: "person" },
        { id: "hair", toolKey: "edit.mask.person_hair", classes: ["hair"], scope: "person" },
        { id: "clothes", toolKey: "edit.mask.person_clothes", classes: ["clothes"], scope: "person" },
      ],
    },
    {
      id: "eyes",
      labelKey: "common.mask.group_eyes",
      items: [
        { id: "eyes", toolKey: "edit.mask.person_eyes", classes: ["eye_l", "eye_r"], scope: "face_parts" },
        { id: "iris", toolKey: "edit.mask.person_iris", classes: ["iris_l", "iris_r"], scope: "face_parts" },
        { id: "brows", toolKey: "edit.mask.person_brows", classes: ["brow_l", "brow_r"], scope: "face_parts" },
        { id: "under_eye", toolKey: "edit.mask.person_under_eye", classes: ["under_eye_l", "under_eye_r"], scope: "face_parts" },
      ],
    },
    {
      id: "lips",
      labelKey: "common.mask.group_lips",
      items: [
        { id: "lips", toolKey: "edit.mask.person_lips", classes: ["lip_upper", "lip_lower"], scope: "face_parts" },
        { id: "teeth", toolKey: "edit.mask.person_teeth", classes: ["teeth"], scope: "face_parts" },
      ],
    },
  ];

  const ALL_ITEMS = PART_GROUPS.flatMap((group) => group.items);

  interface AiMaskDoneSummary {
    kind: "ai.mask";
    sessionId: string;
    maskId?: string;
    paramsVersion: number;
    task: MaskAiTask;
    classes: string[];
    missing: string[];
    capability: ParsingCapability;
    lowConfidence: boolean;
    suggestion?: boolean;
  }

  function isAiMaskSummary(summary: unknown): summary is AiMaskDoneSummary {
    return (
      typeof summary === "object" &&
      summary !== null &&
      (summary as Record<string, unknown>).kind === "ai.mask"
    );
  }

  let {
    sessionId,
    faceRef = null,
    capabilityInfo,
    ongenerated,
  }: {
    sessionId: string;
    faceRef?: FaceRef | null;
    capabilityInfo?: ParsingCapabilityInfo_Serialize;
    ongenerated?: (result: MaskAiReady) => void;
  } = $props();

  const pickerId = $props.id();
  let fetchedCap = $state.raw<ParsingCapabilityInfo_Serialize>();
  let selectedIds = $state.raw<readonly string[]>([]);
  let busy = $state(false);
  let lowConfidence = $state(false);
  let error = $state.raw<IpcError>();
  let stopJob: (() => void) | undefined;

  const activeCap = $derived(capabilityInfo ?? fetchedCap);
  const capability = $derived<ParsingCapability>(activeCap?.capability ?? "none");
  const missingSet = $derived(new Set(activeCap?.missing ?? []));

  function isUnavailable(item: PartItem): boolean {
    if (!activeCap || capability === "none") return true;
    return item.classes.some((cls) => missingSet.has(cls));
  }

  function togglePart(item: PartItem) {
    if (busy || isUnavailable(item)) return;
    selectedIds = selectedIds.includes(item.id)
      ? selectedIds.filter((id) => id !== item.id)
      : [...selectedIds, item.id];
  }

  const chosenItems = $derived(
    ALL_ITEMS.filter((item) => selectedIds.includes(item.id) && !isUnavailable(item)),
  );
  const canGenerate = $derived(!busy && chosenItems.length > 0 && capability !== "none");

  onMount(() => {
    if (capabilityInfo) return;
    let alive = true;
    unwrap(commands.aiParsingCapability()).then(
      (info) => {
        if (alive) fetchedCap = info;
      },
      (cause) => {
        if (alive) error = cause instanceof LiteRawError ? cause.ipc : normalizeError(cause);
      },
    );
    return () => {
      alive = false;
    };
  });

  $effect(() => {
    void sessionId;
    return () => {
      stopJob?.();
      busy = false;
      error = undefined;
      lowConfidence = false;
      selectedIds = [];
    };
  });

  async function generate() {
    if (!canGenerate) return;
    const id = sessionId;
    const classes = chosenItems.flatMap((item) => item.classes);
    const task: MaskAiTask =
      chosenItems.some((item) => item.scope === "face_parts") || faceRef ? "face_parts" : "person";

    busy = true;
    error = undefined;

    type Completion = { ready: MaskAiReady } | { error: IpcError } | { cancelled: true };
    let current = true;
    let jobId: string | undefined;
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- buffers events during invoke outside UI state
    const early = new Map<string, Completion>();
    const stops: Promise<() => void>[] = [];

    const stop = () => {
      current = false;
      early.clear();
      for (const sub of stops) void sub.then((off) => off(), () => {});
      if (stopJob === stop) stopJob = undefined;
    };
    stopJob = stop;

    const complete = (completion: Completion) => {
      stop();
      busy = false;
      if ("ready" in completion) {
        lowConfidence = completion.ready.lowConfidence;
        ongenerated?.(completion.ready);
      } else if ("error" in completion) {
        error = completion.error;
      }
    };

    const receive = (finishedId: string, completion: Completion) => {
      if (!current || id !== sessionId) return;
      if (!jobId) early.set(finishedId, completion);
      else if (finishedId === jobId) complete(completion);
    };

    try {
      stops.push(
        events.jobDone.listen(({ payload }) => {
          if (isAiMaskSummary(payload.summary) && payload.summary.sessionId === id) {
            const s = payload.summary;
            receive(payload.jobId, {
              ready: {
                maskId: s.maskId ?? "",
                paramsVersion: s.paramsVersion,
                classes: s.classes,
                missing: s.missing,
                capability: s.capability,
                lowConfidence: s.lowConfidence,
                suggestion: s.suggestion ?? false,
              },
            });
          }
        }),
        events.jobFailed.listen(({ payload }) => receive(payload.jobId, { error: payload.error })),
        events.jobCancelled.listen(({ payload }) => receive(payload.jobId, { cancelled: true })),
      );
      await Promise.all(stops);
      if (!current || id !== sessionId) return;

      const options = task === "face_parts" ? { classes, faceRef } : { classes };
      const response = await unwrap(commands.maskAiGenerate(id, task, options));
      if (!current || id !== sessionId) return;

      if ("jobId" in response) {
        jobId = response.jobId;
        const buffered = early.get(jobId);
        early.clear();
        if (buffered) complete(buffered);
      } else {
        complete({ ready: response });
      }
    } catch (cause) {
      if (current && id === sessionId) {
        complete({ error: cause instanceof LiteRawError ? cause.ipc : normalizeError(cause) });
      }
    }
  }
</script>

<section class="picker" aria-labelledby={`${pickerId}-title`}>
  <h3 id={`${pickerId}-title`}>{t("common.mask.person_parts_title")}</h3>

  {#if activeCap}
    <AiCapabilityNotice
      capability={activeCap.capability}
      reason={activeCap.reason ?? null}
      {lowConfidence}
    />
  {/if}

  <span id={`${pickerId}-unavailable-reason`} class="sr-only">
    {t("common.mask.ai_class_unavailable")}
  </span>

  {#each PART_GROUPS as group (group.id)}
    <fieldset class="group">
      <legend>{t(group.labelKey)}</legend>
      <div class="parts">
        {#each group.items as item (item.id)}
          <button
            type="button"
            class="part-btn"
            aria-pressed={!isUnavailable(item) && selectedIds.includes(item.id)}
            aria-disabled={isUnavailable(item) || busy}
            aria-describedby={isUnavailable(item) ? `${pickerId}-unavailable-reason` : undefined}
            data-part-id={item.id}
            data-unavailable={isUnavailable(item) ? "true" : undefined}
            data-help-key={item.toolKey}
            {@attach fromAction(help, (): HelpParams => ({
              key: item.toolKey,
              disabledReasonKey: isUnavailable(item) ? "common.mask.ai_class_unavailable" : undefined,
            }))}
            onclick={() => togglePart(item)}
          >
            {tTool(item.toolKey, "label")}
          </button>
        {/each}
      </div>
    </fieldset>
  {/each}

  <button
    type="button"
    class="generate-btn"
    aria-disabled={!canGenerate}
    data-help-key="edit.mask.person_face_skin"
    {@attach fromAction(help, (): HelpParams => "edit.mask.person_face_skin")}
    onclick={generate}
  >
    {busy ? t("common.mask.ai_pending") : t("common.mask.ai_generate")}
  </button>

  {#if error}
    <p role="alert">{t(error.messageKey, error.params ?? undefined)}</p>
  {/if}
</section>

<style>
  .picker {
    display: grid;
    gap: var(--sp-2, 8px);
    color: var(--text-primary, inherit);
    background: var(--bg-panel, transparent);
  }
  h3 {
    margin: 0;
    font-size: 1rem;
  }
  .group {
    border: 1px solid var(--border, currentColor);
    border-radius: var(--r-sm, 4px);
    padding: var(--sp-2, 8px);
    margin: 0;
  }
  .parts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1, 4px);
  }
  .part-btn,
  .generate-btn {
    color: inherit;
    background: var(--bg-elevated, transparent);
    border: 1px solid currentColor;
    border-radius: var(--r-sm, 4px);
    padding: var(--sp-1, 4px) var(--sp-2, 8px);
    cursor: pointer;
  }
  .part-btn[aria-pressed="true"] {
    border-width: 2px;
    font-weight: 700;
  }
  .part-btn[aria-disabled="true"],
  .generate-btn[aria-disabled="true"] {
    opacity: 0.55;
    border-style: dashed;
    cursor: not-allowed;
  }
  .part-btn:focus-visible,
  .generate-btn:focus-visible {
    outline: 2px solid currentColor;
    outline-offset: 2px;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }
</style>
