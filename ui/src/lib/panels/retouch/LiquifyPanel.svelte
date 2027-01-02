<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import { fromAction } from "svelte/attachments";
  import type { CanvasTool } from "../../canvas/tools/CanvasToolHost";
  import { createLiquifyTool } from "../../canvas/tools/LiquifyBrushTool";
  import type { DevelopParamStore } from "../../develop/params/paramStore.svelte";
  import { help, type HelpParams } from "../../help/help.action";
  import { locale, t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { commands, type FaceSummaryDto, type IpcError, type LiquifyBrushToolDto, type LiquifyMetricsDto_Serialize, type LiquifyNoticeDto, type LiquifyOverlayDto } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";

  let { store, face, setSkinTool, imageSize = { width: 1, height: 1 } }: {
    store: DevelopParamStore;
    face?: FaceSummaryDto;
    setSkinTool?: (tool: CanvasTool | null) => boolean;
    imageSize?: { width: number; height: number };
  } = $props();

  // `forehead` is hidden in v1 (CHG-0089 Q3).
  const SLIDERS = ["face_width", "jaw_vline", "chin", "nose_width", "nose_length", "eye_size", "eye_distance", "mouth_size", "smile"] as const;
  type Slider = typeof SLIDERS[number];
  // shortcut: only eye size maps 1:1 to a ceiling (±100 = 15 %, G-03 from 5 % = 33); the other ceilings are on
  // `disp_max_pct` and the context caps have no IPC. Read them from R06 once it exposes them.
  const CEILING: Partial<Record<Slider, number>> = { eye_size: 33 };
  const BRUSHES = [
    ["push", "retouch.liquify.push_brush"], ["pucker", "retouch.liquify.pucker_brush"],
    ["bloat", "retouch.liquify.bloat_brush"], ["reconstruct", "retouch.liquify.reconstruct_brush"],
  ] as const;
  const REASONS = {
    face_profile: "common.liquify.info_face_profile",
    face_too_small: "common.liquify.info_face_too_small",
    face_cut_by_frame: "common.liquify.info_face_cut_by_frame",
    no_landmarks: "common.liquify.info_no_landmarks",
    unbound: "common.liquify.info_unbound",
    manual_size_warn: "common.liquify.manual_size_warn",
  } as const;

  type Layer = { id: string; type: string; face_ref?: { faceId: string }; params?: Record<string, number | boolean>; enabled?: boolean };

  let brush = $state<LiquifyBrushToolDto>();
  let overlayOn = $state(false);
  let size = $state(5);
  let pressure = $state(30);
  let metrics = $state.raw<LiquifyMetricsDto_Serialize>();
  let notices = $state.raw<LiquifyNoticeDto[]>([]);
  let error = $state.raw<IpcError>();
  let overlay: LiquifyOverlayDto | undefined;
  let tool: CanvasTool | undefined;
  let work = Promise.resolve();
  let closed = false;

  const number = $derived(new Intl.NumberFormat(locale.current));
  const layer = $derived.by(() => {
    const layers = store.get("/retouch/layers");
    return Array.isArray(layers) ? (layers as Layer[]).find((entry) =>
      entry?.type === "liquify_face" && entry.face_ref?.faceId === face?.faceId) : undefined;
  });
  const blocked = $derived.by(() => {
    if (!face) return;
    if (face.quality.profile) return "face_profile";
    if (face.quality.tooSmall) return "face_too_small";
    if (face.quality.cutByFrame) return "face_cut_by_frame";
    if (!face.landmarksCount) return "no_landmarks";
  });
  const reasons = $derived([...new Set([
    ...(blocked ? [blocked] : []),
    ...notices.filter((notice) => notice.faceId === null || notice.faceId === face?.faceId).map((notice) => notice.reason),
  ])]);

  const value = (param: Slider) => Number(layer?.params?.[param] ?? 0);
  const limited = $derived(metrics?.faceId === face?.faceId ? (metrics?.limited ?? []) : []);
  const effective = (param: Slider) => Math.round(value(param) * (limited.length ? (metrics?.lambdaEff ?? 1) : 1));
  const valueText = (param: Slider) => limited.length && value(param)
    ? t("common.liquify.effective", { value: number.format(value(param)), effective: number.format(effective(param)) })
    : number.format(value(param));

  function report(cause: unknown) {
    if (!closed) error = cause instanceof LiteRawError ? cause.ipc : normalizeError(cause);
  }

  function faceRef() {
    if (!face) return;
    const { x, y, w, h } = face.bbox;
    const bbox = [x, y, w, h];
    if (!bbox.every((v): v is number => v !== null && Number.isFinite(v))) return;
    return { faceId: face.faceId, bboxNorm: bbox.map((v) => Math.min(1, Math.max(0, v))) };
  }

  function edit(patch: Record<string, number | boolean>) {
    const target = faceRef();
    const session = store;
    if (!target) return work;
    work = work.then(async () => {
      if (closed || store !== session) return;
      error = undefined;
      const old = (session.get("/retouch/layers") as Layer[] | undefined)?.find((entry) =>
        entry?.type === "liquify_face" && entry.face_ref?.faceId === target.faceId);
      const result = await unwrap(commands.retLayerUpsert(session.sessionId, {
        id: old?.id, type: "liquify_face", faceRef: target, params: { ...old?.params, ...patch }, enabled: old?.enabled,
      }));
      if (closed || store !== session) return;
      notices = result.liquifyNotices;
      await session.load();
    }).catch(report);
    return work;
  }

  async function commit(param: Slider, input: HTMLInputElement) {
    let next = input.valueAsNumber;
    const ceiling = CEILING[param];
    // Resistance (05_RETOUCH §7): crossing the ceiling stops there; moving on from it passes.
    if (ceiling !== undefined && Math.abs(next) > ceiling && Math.abs(value(param)) < ceiling) {
      next = Math.sign(next) * ceiling;
      input.valueAsNumber = next;
    }
    const shown = input.valueAsNumber;
    await edit({ [param]: next });
    await tick();
    // A refused write leaves the same snapshot, so Svelte has nothing new to apply.
    if (error && input.isConnected && input.valueAsNumber === shown) input.valueAsNumber = value(param);
  }

  function shiftRange(event: KeyboardEvent & { currentTarget: HTMLInputElement }, done: (input: HTMLInputElement) => void) {
    const direction = ["ArrowRight", "ArrowUp"].includes(event.key) ? 1
      : ["ArrowLeft", "ArrowDown"].includes(event.key) ? -1 : 0;
    if (!event.shiftKey || !direction) return;
    event.preventDefault();
    const input = event.currentTarget;
    if (direction > 0) input.stepUp(10);
    else input.stepDown(10);
    done(input);
  }

  const resetFace = () => edit(Object.fromEntries(SLIDERS.map((param) => [param, 0])));

  // Brush and overlay share one canvas tool; re-activating it is also how the overlay gets redrawn.
  function sync() {
    const mine = !brush && !overlayOn ? undefined : createLiquifyTool({
      sessionId: store.sessionId,
      size: imageSize,
      brush: () => brush,
      radius: () => size / 100,
      pressure: () => pressure,
      overlay: () => (overlayOn ? overlay : undefined),
      onstroke: (warn) => {
        if (warn) notices = [...notices, { faceId: null, reason: "manual_size_warn" }];
        void store.load().catch(report);
      },
      onerror: report,
      deactivate: () => {
        if (tool !== mine) return; // replaced by our own newer tool
        tool = undefined;
        brush = undefined;
        overlayOn = false;
      },
    });
    const had = tool;
    tool = mine;
    if (mine) {
      if (!setSkinTool?.(mine)) {
        tool = undefined;
        brush = undefined;
        overlayOn = false;
      }
    } else if (had) setSkinTool?.(null);
  }

  function toggleBrush(next: LiquifyBrushToolDto) {
    brush = brush === next ? undefined : next;
    sync();
  }

  function toggleOverlay() {
    if (!setSkinTool || !face || blocked) return;
    overlayOn = !overlayOn;
    overlay = undefined;
    sync();
  }

  const resize = (delta: number) => (size = Math.min(25, Math.max(1, size + delta)));

  function onkeydown(event: KeyboardEvent) {
    const target = event.target as HTMLElement | null;
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
    if (target?.matches?.("textarea, select, input:not([type=range], [type=checkbox])")) return;
    if (event.code === "KeyL" && setSkinTool) {
      if (event.shiftKey) toggleOverlay();
      else toggleBrush(brush ?? "push");
    } else if (brush && (event.code === "BracketLeft" || event.code === "BracketRight")) {
      resize(event.code === "BracketLeft" ? -1 : 1);
    } else return;
    event.preventDefault();
  }

  // Metrics are measured after a debounce, so ask again for a short while.
  async function refresh(id: string, faceId: string, current: () => boolean) {
    for (let attempt = 0; attempt < 5; attempt++) {
      const result = await unwrap(commands.retGetMetrics(id));
      if (!current()) return;
      const found = result.liquify?.find((entry) => entry.faceId === faceId);
      if (result.liquifyNotices?.length) notices = result.liquifyNotices;
      if (found) {
        metrics = found;
        return;
      }
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  }

  $effect(() => {
    const faceId = face?.faceId;
    const active = layer;
    const on = overlayOn;
    const id = store.sessionId;
    void store.get("/retouch/layers"); // manual strokes move the overlay too
    let current = true;
    untrack(() => {
      metrics = undefined;
      overlay = undefined;
      if (!faceId) return;
      if (active) void refresh(id, faceId, () => current).catch(report);
      if (on && !blocked) {
        void unwrap(commands.retLiquifyOverlay(id, faceId)).then((result) => {
          if (!current) return;
          overlay = result;
          sync();
        }).catch(report);
      }
    });
    return () => { current = false; };
  });

  onDestroy(() => {
    closed = true;
    if (tool) setSkinTool?.(null);
  });
</script>

<svelte:window {onkeydown} />

{#snippet range(key: ToolKey, current: number, min: number, max: number, set: (next: number) => void)}
  <label>
    <span class="value">{tTool(key, "label")} <span aria-hidden="true">{number.format(current)}</span></span>
    <input type="range" {min} {max} step="1" value={current} aria-label={tTool(key, "label")}
      data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
      oninput={(event) => set(event.currentTarget.valueAsNumber)} />
  </label>
{/snippet}

<section aria-label={t("common.liquify.title")}>
  <h3>{t("common.liquify.title")}</h3>
  {#if face}
    {#key face.faceId}
      {#each SLIDERS as param (param)}
        {const key = $derived(`retouch.liquify.${param}` as const)}
        <div class="row">
          <label>
            <span class="value">{tTool(key, "label")} <span aria-hidden="true">{valueText(param)}</span></span>
            <input type="range" min={param === "smile" ? 0 : -100} max="100" step="1" value={value(param)} disabled={!!blocked}
              list={CEILING[param] ? `liquify-${param}` : undefined}
              aria-label={tTool(key, "label")} aria-valuetext={valueText(param)}
              data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
              onchange={(event) => void commit(param, event.currentTarget)}
              onkeydown={(event) => shiftRange(event, (input) => void commit(param, input))} />
            {#if CEILING[param]}
              <datalist id={`liquify-${param}`}><option value={CEILING[param]}></option></datalist>
              <span>{t("common.liquify.ceiling", { value: number.format(CEILING[param]) })}</span>
            {/if}
          </label>
          <button type="button" disabled={!!blocked || !value(param)}
            aria-label={t("common.liquify.reset_value", { name: tTool(key, "label") })}
            data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
            onclick={() => edit({ [param]: 0 })}><span aria-hidden="true">↺</span></button>
        </div>
      {/each}
      <label class="row">
        <input type="checkbox" checked={layer?.params?.protect_lines !== false} disabled={!!blocked}
          aria-label={tTool("retouch.liquify.protect_lines", "label")}
          data-help-key="retouch.liquify.protect_lines" {@attach fromAction(help, (): HelpParams => "retouch.liquify.protect_lines")}
          onchange={(event) => void edit({ protect_lines: event.currentTarget.checked })} />
        {tTool("retouch.liquify.protect_lines", "label")}
      </label>
      <button type="button" disabled={!!blocked || !layer}
        data-help-key="retouch.liquify.reset_face" {@attach fromAction(help, (): HelpParams => "retouch.liquify.reset_face")}
        onclick={resetFace}>{tTool("retouch.liquify.reset_face", "label")}</button>
    {/key}
  {/if}
  <div class="row">
    {#each BRUSHES as [mode, key] (mode)}
      <button type="button" aria-pressed={brush === mode} disabled={!setSkinTool}
        data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
        onclick={() => toggleBrush(mode)}>{tTool(key, "label")}</button>
    {/each}
  </div>
  {@render range("retouch.liquify.brush_size", size, 1, 25, (next) => (size = next))}
  {@render range("retouch.liquify.brush_pressure", pressure, 1, 100, (next) => (pressure = next))}
  <button type="button" aria-pressed={overlayOn} aria-keyshortcuts="Shift+L" disabled={!setSkinTool || !face || !!blocked}
    data-help-key="retouch.face.landmark_overlay" {@attach fromAction(help, (): HelpParams => "retouch.face.landmark_overlay")}
    onclick={toggleOverlay}>{tTool("retouch.face.landmark_overlay", "label")}</button>
  <div role="status">
    {#if overlayOn}<div>{t("common.liquify.overlay_on")}</div>{/if}
    {#each limited as limit (limit)}
      <div><span aria-hidden="true">⚠</span> <span>{t(`common.liquify.limited_${limit}`)}</span></div>
    {/each}
    {#each reasons as reason (reason)}<div>{t(REASONS[reason as keyof typeof REASONS])}</div>{/each}
    {#if error}<div>{t(error.messageKey, error.params ?? undefined)}</div>{/if}
  </div>
</section>

<style>
  section, label {
    display: grid;
    gap: var(--sp-1);
    min-inline-size: 0;
  }
  section { gap: var(--sp-2); }
  h3 { margin: 0; font-size: inherit; }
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
  .row > label:first-child:not(.row) { flex: 1; }
  button {
    color: var(--text-primary);
    background: var(--bg-elevated);
    border: 1px solid currentColor;
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
  }
  button[aria-pressed="true"] {
    font-weight: bold;
    box-shadow: inset 0 0 0 1px currentColor;
  }
  :is(button, input):focus-visible {
    outline: 2px solid currentColor;
    outline-offset: 2px;
  }
</style>
