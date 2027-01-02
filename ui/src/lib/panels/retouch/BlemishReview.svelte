<script module lang="ts">
  import type { BlemishProposalDto } from "../../ipc/bindings";

  export type BlemishOverlayShape = "filled-circle" | "hollow-circle" | "triangle";

  /** Maps a proposal's selection and keep-default state to its non-colour overlay shape (AC-R02-14). */
  export function blemishShape(
    proposal: Pick<BlemishProposalDto, "keepDefault">,
    selected: boolean,
  ): BlemishOverlayShape {
    if (selected) return "filled-circle";
    return proposal.keepDefault ? "triangle" : "hollow-circle";
  }

  /** Projects normalized frame-O coordinates through a 3x3 row-major oToV homography. */
  export function mapFrameOToView(
    oToV: readonly (number | null)[],
    x: number,
    y: number,
  ): [number, number] | null {
    if (oToV.length !== 9) return null;
    const mat: number[] = [];
    for (let i = 0; i < 9; i++) {
      const v = oToV[i];
      if (typeof v !== "number" || !Number.isFinite(v)) return null;
      mat.push(v);
    }
    const u = mat[0] * x + mat[1] * y + mat[2];
    const v = mat[3] * x + mat[4] * y + mat[5];
    const w = mat[6] * x + mat[7] * y + mat[8];
    if (!Number.isFinite(w) || Math.abs(w) <= 1e-6) return null;
    return [u / w, v / w];
  }

  /** Draws status-coded proposal shapes (filled circle, hollow circle, triangle) on the tool canvas. */
  export function drawBlemishOverlay(
    ctx: CanvasRenderingContext2D,
    proposals: readonly BlemishProposalDto[],
    selectedIds: ReadonlySet<string>,
    toCss: (u: number, v: number) => readonly [number, number],
    oToV: readonly (number | null)[],
    activeId?: string,
  ): void {
    ctx.save();
    for (const p of proposals) {
      if (typeof p.x !== "number" || typeof p.y !== "number" || !Number.isFinite(p.x) || !Number.isFinite(p.y)) continue;
      const viewPt = mapFrameOToView(oToV, p.x, p.y);
      if (!viewPt) continue;
      const [cx, cy] = toCss(viewPt[0], viewPt[1]);
      const radius = 6;
      const shape = blemishShape(p, selectedIds.has(p.id));
      ctx.lineWidth = p.id === activeId ? 3 : 2;
      if (shape === "filled-circle") {
        ctx.fillStyle = "#22c55e";
        ctx.strokeStyle = "#000";
        ctx.beginPath();
        ctx.arc(cx, cy, radius, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
      } else if (shape === "hollow-circle") {
        ctx.strokeStyle = "#f59e0b";
        ctx.beginPath();
        ctx.arc(cx, cy, radius, 0, Math.PI * 2);
        ctx.stroke();
      } else {
        ctx.strokeStyle = "#38bdf8";
        ctx.beginPath();
        ctx.moveTo(cx, cy - radius);
        ctx.lineTo(cx + radius * 0.866, cy + radius * 0.5);
        ctx.lineTo(cx - radius * 0.866, cy + radius * 0.5);
        ctx.closePath();
        ctx.stroke();
      }
    }
    ctx.restore();
  }
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import { fromAction } from "svelte/attachments";
  import type { CanvasTool } from "../../canvas/tools/CanvasToolHost";
  import type { DevelopParamStore } from "../../develop/params/paramStore.svelte";
  import { help, type HelpParams } from "../../help/help.action";
  import { locale, t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import {
    commands,
    events,
    type BlemishDetection,
    type BlemishKindDto,
    type FaceSummaryDto,
    type IpcError,
  } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";

  type RetouchLayer = {
    id: string;
    type: string;
    auto?: boolean;
    face_ref?: { faceId: string; bboxNorm?: number[] };
    ai?: unknown;
    params?: Record<string, unknown>;
    opacity?: number;
    enabled?: boolean;
  };

  let { store, face, setSkinTool }: {
    store: DevelopParamStore;
    face?: FaceSummaryDto;
    setSkinTool?: (tool: CanvasTool | null) => boolean;
  } = $props();

  const KIND_KEYS = {
    acne: "common.blemish.kind_acne",
    dark_spot: "common.blemish.kind_dark_spot",
    mole: "common.blemish.kind_mole",
    scar: "common.blemish.kind_scar",
    freckle_field: "common.blemish.kind_freckle_field",
  } as const satisfies Record<BlemishKindDto, string>;

  const DEFAULT_DARK_AI = {
    task: "face_parts",
    classes: ["under_eye_l", "under_eye_r"],
    model: "face_parts@1",
    capability: "cpu",
  };

  let sensitivity = $state(50);
  let detecting = $state(false);
  let activeJobId = $state<string>();
  let detection = $state.raw<BlemishDetection>();
  let selectedIds = $state.raw(new Set<string>());
  let baselineSelected = $state.raw(new Set<string>());
  let focusedId = $state<string>();
  let oToV = $state.raw<readonly (number | null)[]>([1, 0, 0, 0, 1, 0, 0, 0, 1]);
  let skippedSpotsCount = $state(0);
  let appliedCount = $state<number>();
  let noReference = $state(false);
  let stale = $state(false);
  let error = $state.raw<IpcError>();
  let tool: CanvasTool | undefined;
  let stopDetect: (() => void) | undefined;
  let work = Promise.resolve();
  let closed = false;

  const number = $derived(new Intl.NumberFormat(locale.current));
  const faceId = $derived(face?.faceId);
  const faceRef = $derived.by(() => {
    if (!face) return;
    const { x, y, w, h } = face.bbox;
    const bbox = [x, y, w, h];
    if (bbox.every((v): v is number => v !== null && Number.isFinite(v))) {
      return { faceId: face.faceId, bboxNorm: bbox.map((v) => Math.min(1, Math.max(0, v))) };
    }
  });

  const layers = $derived.by(() => {
    const raw = store.get("/retouch/layers");
    return Array.isArray(raw) ? (raw as RetouchLayer[]) : [];
  });

  function findLayer(kind: "blemish" | "dark_circle"): RetouchLayer | undefined {
    const matching = layers.filter((layer) =>
      layer?.type === kind && typeof layer.id === "string" &&
      (!faceId || layer.face_ref?.faceId === faceId));
    return matching.find((layer) => !layer.auto) ?? matching[0];
  }

  const blemishLayer = $derived(findLayer("blemish"));
  const darkCircleLayer = $derived(findLayer("dark_circle"));
  const proposals = $derived(detection?.proposals ?? []);
  const canApply = $derived(Boolean(
    detection &&
    (selectedIds.size > 0 || [...baselineSelected].some((id) => !selectedIds.has(id))),
  ));

  function report(cause: unknown) {
    if (closed) return;
    const ipc = cause instanceof LiteRawError ? cause.ipc : normalizeError(cause);
    error = ipc;
    if (ipc.code === "E_INVALID_STATE") stale = true;
  }

  function itemLabel(p: BlemishProposalDto, selected: boolean): string {
    const stateKey = selected
      ? "common.blemish.state_selected"
      : p.keepDefault
        ? "common.blemish.state_keep"
        : "common.blemish.state_unselected";
    return t("common.blemish.item_label", {
      kind: t(KIND_KEYS[p.kind]),
      score: Math.round((p.score ?? 0) * 100),
      state: t(stateKey),
    });
  }

  function syncOverlay() {
    if (!setSkinTool) return;
    if (!proposals.length) {
      if (tool) {
        tool = undefined;
        setSkinTool(null);
      }
      return;
    }
    const mine: CanvasTool = {
      id: "heal",
      toolKey: "retouch.heal.auto_detect",
      cursor: "default",
      onPointerDown(pointer) {
        let bestId: string | undefined;
        let bestDist = 0.04;
        for (const p of proposals) {
          if (typeof p.x !== "number" || typeof p.y !== "number") continue;
          const pt = mapFrameOToView(oToV, p.x, p.y);
          if (!pt) continue;
          const dist = Math.hypot(pt[0] - pointer.u, pt[1] - pointer.v);
          if (dist < bestDist) {
            bestDist = dist;
            bestId = p.id;
          }
        }
        if (bestId) toggleProposal(bestId);
      },
      onPointerMove() {},
      onPointerUp() {},
      onKey: () => false,
      draw(ctx, toCss) {
        drawBlemishOverlay(ctx, proposals, selectedIds, toCss, oToV, focusedId);
      },
      deactivate() {
        if (tool === mine) tool = undefined;
      },
    };
    tool = mine;
    if (!setSkinTool(mine)) tool = undefined;
  }

  function toggleProposal(id: string) {
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- replaced atomically in $state.raw
    const next = new Set(selectedIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selectedIds = next;
    syncOverlay();
  }

  function onProposalKey(event: KeyboardEvent, id: string) {
    if (event.key === " ") {
      event.preventDefault();
      toggleProposal(id);
    }
  }

  async function detect() {
    if (detecting) return;
    stopDetect?.();
    const sessionId = store.sessionId;
    detecting = true;
    activeJobId = undefined;
    error = undefined;
    stale = false;
    skippedSpotsCount = 0;
    appliedCount = undefined;

    type Completion = { result: BlemishDetection } | { error: IpcError } | { cancelled: true };
    let current = true;
    let jobId: string | undefined;
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- buffers events during invoke
    const early = new Map<string, Completion>();
    const stops: Promise<() => void>[] = [];

    const stop = () => {
      current = false;
      early.clear();
      for (const sub of stops) void sub.then((off) => off(), () => {});
      if (stopDetect === stop) stopDetect = undefined;
    };
    stopDetect = stop;

    const complete = (completion: Completion) => {
      stop();
      detecting = false;
      activeJobId = undefined;
      if ("result" in completion) {
        detection = completion.result;
        const initial = new Set(completion.result.proposals.filter((p) => p.selected).map((p) => p.id));
        selectedIds = initial;
        baselineSelected = new Set(initial);
        syncOverlay();
      } else if ("error" in completion) {
        error = completion.error;
      }
    };

    const receive = (finishedId: string, completion: Completion) => {
      if (!current || sessionId !== store.sessionId) return;
      if (!jobId) early.set(finishedId, completion);
      else if (finishedId === jobId) complete(completion);
    };

    try {
      stops.push(
        events.jobDone.listen(({ payload }) => {
          const summary = payload.summary as BlemishDetection | null;
          if (summary && typeof summary.detectionId === "string" && Array.isArray(summary.proposals)) {
            receive(payload.jobId, { result: summary });
          }
        }).catch(() => () => {}),
        events.jobFailed.listen(({ payload }) => receive(payload.jobId, { error: payload.error })).catch(() => () => {}),
        events.jobCancelled.listen(({ payload }) => receive(payload.jobId, { cancelled: true })).catch(() => () => {}),
      );
      await Promise.all(stops);
      if (!current || sessionId !== store.sessionId) return;

      void unwrap(commands.geomViewMap(sessionId)).then((map) => {
        if (!closed && sessionId === store.sessionId) {
          oToV = map.oToV;
          syncOverlay();
        }
      }).catch(() => {});

      const response = await unwrap(
        commands.retBlemishDetect(sessionId, sensitivity, true, true, faceId ? [faceId] : null),
      );
      if (!current || sessionId !== store.sessionId) return;
      if ("jobId" in response) {
        jobId = response.jobId;
        activeJobId = response.jobId;
        const completion = early.get(jobId);
        early.clear();
        if (completion) complete(completion);
      } else {
        complete({ result: response });
      }
    } catch (cause) {
      if (current && sessionId === store.sessionId) {
        complete({ error: cause instanceof LiteRawError ? cause.ipc : normalizeError(cause) });
      }
    }
  }

  function cancelDetect() {
    if (activeJobId) void commands.jobCancel(activeJobId).catch(() => {});
  }

  function applyProposals() {
    const active = detection;
    if (!active) return;
    const proposalIds = [...selectedIds];
    const deselectedIds = [...baselineSelected].filter((id) => !selectedIds.has(id));
    work = work.then(async () => {
      if (closed) return;
      error = undefined;
      const result = await unwrap(commands.retBlemishApply(
        store.sessionId,
        active.detectionId,
        proposalIds,
        deselectedIds.length ? deselectedIds : null,
      ));
      if (closed) return;
      await store.load();
      if (closed) return;
      skippedSpotsCount = result.skippedSpots.length;
      appliedCount = result.applied;
      stale = false;
      baselineSelected = new Set(selectedIds);
    }).catch(report);
  }

  function editBlemishAmount(amount: number) {
    const layer = blemishLayer;
    if (!layer) return;
    work = work.then(async () => {
      if (closed) return;
      error = undefined;
      await unwrap(commands.retLayerUpsert(store.sessionId, {
        id: layer.id,
        type: "blemish",
        faceRef: layer.face_ref,
        ai: layer.ai,
        params: { amount },
        opacity: layer.opacity,
        enabled: layer.enabled,
      }));
      await store.load();
    }).catch(report);
  }

  function editDarkCircleAmount(amount: number) {
    const layer = darkCircleLayer;
    const targetRef = layer?.face_ref ?? faceRef;
    if (!targetRef) return;
    const targetFaceId = targetRef.faceId;
    work = work.then(async () => {
      if (closed) return;
      error = undefined;
      const result = await unwrap(commands.retLayerUpsert(store.sessionId, {
        id: layer?.id,
        type: "dark_circle",
        faceRef: targetRef,
        ai: layer?.ai ?? DEFAULT_DARK_AI,
        params: { amount },
        opacity: layer?.opacity,
        enabled: layer?.enabled,
      }));
      if (closed) return;
      const metric = result.metrics.find((m) => m.faceId === targetFaceId);
      noReference = Boolean(metric && amount > 0 && metric.darkCircleDl === 0);
      await store.load();
    }).catch(report);
  }

  function shiftRange(event: KeyboardEvent & { currentTarget: HTMLInputElement }, commit: (value: number) => void) {
    const direction = ["ArrowRight", "ArrowUp"].includes(event.key) ? 1
      : ["ArrowLeft", "ArrowDown"].includes(event.key) ? -1 : 0;
    if (!event.shiftKey || !direction) return;
    event.preventDefault();
    const input = event.currentTarget;
    if (direction > 0) input.stepUp(10);
    else input.stepDown(10);
    commit(input.valueAsNumber);
  }

  onDestroy(() => {
    closed = true;
    stopDetect?.();
    if (tool) setSkinTool?.(null);
  });
</script>

{#snippet slider(key: ToolKey, value: number, commit: (value: number) => void, onInput?: (value: number) => void)}
  <label class="slider">
    <span class="value">{tTool(key, "label")} <span aria-hidden="true">{number.format(value)}</span></span>
    <input
      type="range"
      min={0}
      max={100}
      step={1}
      {value}
      aria-label={tTool(key, "label")}
      data-help-key={key}
      {@attach fromAction(help, (): HelpParams => key)}
      oninput={(event) => onInput?.(event.currentTarget.valueAsNumber)}
      onchange={(event) => commit(event.currentTarget.valueAsNumber)}
      onkeydown={(event) => shiftRange(event, commit)}
    />
  </label>
{/snippet}

<fieldset class="blemish">
  <legend>{tTool("retouch.skin.acne", "label")}</legend>

  {@render slider("retouch.heal.sensitivity", sensitivity, (v) => (sensitivity = v), (v) => (sensitivity = v))}

  <div class="row">
    <button
      type="button"
      disabled={detecting}
      aria-label={tTool("retouch.heal.auto_detect", "label")}
      data-help-key="retouch.heal.auto_detect"
      {@attach fromAction(help, (): HelpParams => "retouch.heal.auto_detect")}
      onclick={detect}
    >
      {tTool("retouch.heal.auto_detect", "label")}
    </button>
    {#if detecting && activeJobId}
      <button
        type="button"
        aria-label={tTool("retouch.heal.cancel", "label")}
        data-help-key="retouch.heal.cancel"
        {@attach fromAction(help, (): HelpParams => "retouch.heal.cancel")}
        onclick={cancelDetect}
      >
        {t("common.button.cancel")}
      </button>
    {/if}
    {#if detection}
      <button
        type="button"
        disabled={!canApply}
        aria-label={tTool("retouch.heal.apply", "label")}
        data-help-key="retouch.heal.apply"
        {@attach fromAction(help, (): HelpParams => "retouch.heal.apply")}
        onclick={applyProposals}
      >
        {tTool("retouch.heal.apply", "label")}
      </button>
    {/if}
  </div>

  {#if proposals.length}
    <ul role="list" data-blemish-list aria-label={t("common.blemish.list_label")}>
      {#each proposals as p (p.id)}
        {const checked = $derived(selectedIds.has(p.id))}
        {const shape = $derived(blemishShape(p, checked))}
        <li>
          <button
            type="button"
            role="checkbox"
            aria-checked={checked}
            aria-label={itemLabel(p, checked)}
            data-help-key="retouch.heal.auto_detect"
            {@attach fromAction(help, (): HelpParams => "retouch.heal.auto_detect")}
            onfocus={() => { focusedId = p.id; syncOverlay(); }}
            onblur={() => { if (focusedId === p.id) { focusedId = undefined; syncOverlay(); } }}
            onclick={() => toggleProposal(p.id)}
            onkeydown={(event) => onProposalKey(event, p.id)}
          >
            <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true" data-shape={shape}>
              {#if shape === "filled-circle"}
                <circle cx="7" cy="7" r="5" fill="currentColor" stroke="currentColor" stroke-width="1.5" />
              {:else if shape === "hollow-circle"}
                <circle cx="7" cy="7" r="5" fill="none" stroke="currentColor" stroke-width="1.5" />
              {:else}
                <polygon points="7,2 12,11 2,11" fill="none" stroke="currentColor" stroke-width="1.5" />
              {/if}
            </svg>
            <span>{itemLabel(p, checked)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if blemishLayer}
    {@render slider("retouch.heal.blemish_amount", Number(blemishLayer.params?.amount ?? 100), editBlemishAmount)}
  {/if}

  {#if faceRef || darkCircleLayer}
    {@render slider("retouch.skin.dark_circle_amount", Number(darkCircleLayer?.params?.amount ?? 0), editDarkCircleAmount)}
  {/if}

  <div role="status">
    {#if detecting}
      <div>{t("common.blemish.detecting")}</div>
    {:else if detection && !proposals.length}
      <div>{t("common.blemish.no_proposals")}</div>
    {:else if detection}
      <div>{t("common.blemish.summary", { selected: selectedIds.size, total: proposals.length })}</div>
    {/if}
    {#if appliedCount !== undefined}
      <div>{t("common.blemish.applied", { count: appliedCount })}</div>
    {/if}
    {#if skippedSpotsCount > 0}
      <div>{t("common.blemish.info_no_source", { count: skippedSpotsCount })}</div>
    {/if}
    {#if noReference}
      <div>{t("common.skin.info_no_reference")}</div>
    {/if}
    {#if stale}
      <div>{t("common.blemish.stale_hint")}</div>
    {/if}
    {#if error}
      <div>{t(error.messageKey, error.params ?? undefined)}</div>
    {/if}
  </div>
</fieldset>

<style>
  fieldset, .slider {
    display: grid;
    gap: var(--sp-1);
    min-inline-size: 0;
  }
  fieldset {
    margin: 0;
    padding: var(--sp-2);
    border: 1px solid var(--border);
  }
  .value {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-1);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1);
  }
  ul {
    display: grid;
    gap: var(--sp-1);
    padding: 0;
    margin: 0;
    list-style: none;
    max-block-size: 12rem;
    overflow-y: auto;
  }
  li button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    text-align: start;
  }
  button {
    color: var(--text-primary);
    background: var(--bg-elevated);
    border: 1px solid currentColor;
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
  }
  button[aria-checked="true"] {
    font-weight: bold;
    box-shadow: inset 0 0 0 1px currentColor;
  }
  :is(button, input):focus-visible {
    outline: 2px solid currentColor;
    outline-offset: 2px;
  }
</style>
