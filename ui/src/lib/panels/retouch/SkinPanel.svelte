<script module lang="ts">
  type StrokePoint = { u: number; v: number; pressure: number };
  const MAX_POINTS = 4096;

  /** M01 lrs1: preserve corners and pressure changes before quantizing in frame O. */
  export function encodeStroke(points: readonly StrokePoint[], longEdge: number): string {
    const keep = new Uint8Array(points.length);
    keep[0] = keep[points.length - 1] = 1;
    const spans = [[0, points.length - 1]];
    const tolerance = (0.25 / longEdge) ** 2;
    while (spans.length) {
      const [first, last] = spans.pop()!;
      const a = points[first], b = points[last];
      const dx = b.u - a.u, dy = b.v - a.v;
      const length = dx * dx + dy * dy;
      let split = first;
      let furthest = tolerance;
      for (let i = first + 1; i < last; ++i) {
        const point = points[i];
        if (Math.abs(point.pressure - points[i - 1].pressure) > 8 / 255) {
          split = i;
          break;
        }
        const x = point.u - a.u, y = point.v - a.v;
        const at = length ? Math.min(1, Math.max(0, (x * dx + y * dy) / length)) : 0;
        const distance = (x - at * dx) ** 2 + (y - at * dy) ** 2;
        if (distance > furthest) {
          split = i;
          furthest = distance;
        }
      }
      if (split !== first) {
        keep[split] = 1;
        spans.push([first, split], [split, last]);
      }
    }
    const kept = points.filter((_, i) => keep[i]);
    const bytes = [1];
    function varint(n: number) {
      while (n >= 128) {
        bytes.push((n & 127) | 128);
        n >>>= 7;
      }
      bytes.push(n);
    }
    varint(kept.length);
    let prevX = 0, prevY = 0;
    for (const [i, point] of kept.entries()) {
      const x = Math.round(point.u * 65535), y = Math.round(point.v * 65535);
      if (i === 0) bytes.push(x & 255, x >> 8, y & 255, y >> 8);
      else {
        const dx = x - prevX, dy = y - prevY;
        varint((dx << 1) ^ (dx >> 31));
        varint((dy << 1) ^ (dy >> 31));
      }
      bytes.push(Math.round(point.pressure * 255));
      prevX = x;
      prevY = y;
    }
    return "lrs1:" + btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
  }
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import { fromAction } from "svelte/attachments";
  import { compareStore } from "../../canvas/compare/compareStore.svelte";
  import { invertMat3, mapViewToMask } from "../../canvas/maskOverlay";
  import type { CanvasPointer, CanvasTool } from "../../canvas/tools/CanvasToolHost";
  import type { DevelopParamStore } from "../../develop/params/paramStore.svelte";
  import { help, type HelpParams } from "../../help/help.action";
  import { locale, t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { commands, type FaceSummaryDto, type FeatureNoticeDto, type IpcError, type LayerInput_Deserialize, type SkinLevel, type SkinSkipReason, type ToneNoticeDto } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import BlemishReview from "./BlemishReview.svelte";
  import FacePicker from "./FacePicker.svelte";
  import FeaturesPanel from "./FeaturesPanel.svelte";
  import LiquifyPanel from "./LiquifyPanel.svelte";
  import SkinTone from "./SkinTone.svelte";

  type Dict = Record<string, unknown>;
  type Layer = {
    id: string; type: "skin_smooth" | "dnb_manual" | "eye_enhance" | "teeth_whiten" | "blemish" | "dark_circle" | "skin_even" | "skin_redness" | "skin_tone"; params: Dict; auto?: boolean;
    face_ref?: { faceId: string; bboxNorm?: number[] }; ai?: unknown; mask?: { ref: string };
    opacity?: number; enabled?: boolean; algo?: unknown;
  };
  type Sign = "dodge" | "burn";

  let { store, imageId, longEdge = 1, imageSize, setSkinTool, toggleSkinCompare }: {
    store: DevelopParamStore;
    imageId?: string;
    longEdge?: number;
    imageSize?: { width: number; height: number };
    setSkinTool?: (tool: CanvasTool | null) => boolean;
    toggleSkinCompare?: () => void;
  } = $props();
  const levels = [
    ["light", "retouch.skin.smooth_natural"], ["natural", "retouch.skin.smooth_medium"], ["studio", "retouch.skin.smooth_strong"],
  ] as const;
  const modes = [
    ["highpass", "retouch.skin.mode_highpass"], ["freqsep", "retouch.skin.mode_freqsep"], ["neutral_gray", "retouch.skin.mode_neutral_gray"],
  ] as const;
  const signs = [["dodge", "retouch.skin.dnb_manual_dodge"], ["burn", "retouch.skin.dnb_manual_burn"]] as const;
  const skipKeys = {
    face_too_small: "common.skin.info_face_too_small",
    ai_low_confidence: "common.skin.info_low_confidence",
    no_face: "common.error.no_face",
  } as const satisfies Record<SkinSkipReason, string>;
  const defaults = {
    mode: "highpass", amount: 35, texture: 70, dnb: 30, fs_low: 80, fs_high: 60, fs_radius: 1,
    dnb_scale: "medium", dnb_burn: 70, dnb_contour: 50,
  };

  let face = $state.raw<FaceSummaryDto>();
  const faceId = $derived(face?.faceId);
  let flow = $state(2);
  let brush = $state<Sign>();
  let observe = $state(false);
  let observing = $state(false);
  let featureNotices = $state.raw<FeatureNoticeDto[]>([]);
  let toneNotices = $state.raw<ToneNoticeDto[]>([]);
  let skips = $state<SkinSkipReason[]>([]);
  let scaleFallback = $state(false);
  let error = $state<IpcError>();
  let work = Promise.resolve();
  let closed = false;
  const currentLayers = () => {
    const value = store.get("/retouch/layers");
    return Array.isArray(value) ? value.filter((layer): layer is Layer =>
      !!layer && typeof layer.id === "string" && !!layer.params &&
      (layer.type === "skin_smooth" || layer.type === "dnb_manual" ||
        layer.type === "eye_enhance" || layer.type === "teeth_whiten" ||
        layer.type === "blemish" || layer.type === "dark_circle" ||
        layer.type === "skin_even" || layer.type === "skin_redness" || layer.type === "skin_tone")) : [];
  };
  const selectedLayer = $derived(currentLayers().find((layer) =>
    layer.type === "skin_smooth" && (!faceId || layer.face_ref?.faceId === faceId)));
  const settings = $derived(selectedLayer && settingsOf(selectedLayer));
  const mode = $derived(settings?.mode === "ai" ? "freqsep" : settings?.mode);
  const number = $derived(new Intl.NumberFormat(locale.current, { maximumFractionDigits: 2 }));
  const comparing = $derived(imageId ? compareStore.get(imageId).mode === "split" : false);

  function settingsOf(layer: Layer) {
    const { smooth, tex_keep, ...params } = layer.params;
    const legacy = layer.algo !== undefined || smooth !== undefined || tex_keep !== undefined;
    return {
      ...defaults,
      ...(legacy ? { mode: layer.algo === "studio" ? "freqsep" : "highpass", amount: smooth ?? 0, texture: tex_keep ?? 100, dnb: 0 } : {}),
      ...params,
    };
  }

  function layerInput(layer: Layer): LayerInput_Deserialize {
    return { id: layer.id, type: layer.type, params: layer.params, faceRef: layer.face_ref,
      ai: layer.ai, maskRef: layer.mask?.ref, opacity: layer.opacity, enabled: layer.enabled };
  }

  function report(cause: unknown) {
    error = cause instanceof LiteRawError ? cause.ipc : normalizeError(cause);
  }

  function change(run: () => Promise<unknown>) {
    work = work.then(async () => {
      error = undefined;
      await run();
      await store.load();
    }).catch((cause) => { if (!closed) report(cause); });
  }

  function apply(level: SkinLevel) {
    const target = faceId;
    change(async () => {
      const result = await unwrap(commands.retApplyAuto(store.sessionId, level, target ? [target] : null, null, null));
      skips = [...new Set(result.skipped.map(({ reason }) => reason))];
      featureNotices = [
        ...featureNotices.filter((notice) => notice.type === "lip_color" || (target && notice.faceId !== target)),
        ...result.featureNotices,
      ];
      toneNotices = [
        ...toneNotices.filter((notice) => target && notice.faceId !== target),
        ...(result.toneNotices ?? []),
      ];
      scaleFallback = false;
    });
  }

  function removeAuto() {
    const target = faceId;
    change(async () => {
      const ids = currentLayers().filter((layer) =>
        (layer.type === "skin_smooth" || layer.type === "eye_enhance" || layer.type === "teeth_whiten" ||
          layer.type === "blemish" || layer.type === "dark_circle" ||
          layer.type === "skin_even" || layer.type === "skin_redness" || layer.type === "skin_tone") &&
        layer.auto && (!target || layer.face_ref?.faceId === target)).map(({ id }) => id);
      if (ids.length) await unwrap(commands.retLayerDelete(store.sessionId, ids));
      featureNotices = featureNotices.filter((notice) => notice.type === "lip_color" || (target && notice.faceId !== target));
      toneNotices = toneNotices.filter((notice) => target && notice.faceId !== target);
      skips = [];
      scaleFallback = false;
    });
  }

  function edit(patch: Dict, enabled?: boolean) {
    const id = selectedLayer?.id;
    if (!id) return;
    change(async () => {
      const layer = currentLayers().find((entry) => entry.id === id);
      if (!layer) return;
      const result = await unwrap(commands.retLayerUpsert(store.sessionId, {
        ...layerInput(layer), enabled: enabled ?? layer.enabled, params: { ...settingsOf(layer), ...patch },
      }));
      scaleFallback = result.scaleFallback;
    });
  }

  async function toggleObserve() {
    if (observing) return;
    observing = true;
    error = undefined;
    const id = store.sessionId;
    try {
      await unwrap(commands.retSetOverlay(id, observe ? "none" : "dnb_observe"));
      observe = !observe;
      if (closed && observe) await unwrap(commands.retSetOverlay(id, "none"));
    } catch (cause) {
      if (!closed) report(cause);
    } finally {
      observing = false;
    }
  }

  onDestroy(() => {
    closed = true;
    if (brush) setSkinTool?.(null);
    if (observe && !observing) void commands.retSetOverlay(store.sessionId, "none").catch(() => {});
  });

  function selectFace(selected: FaceSummaryDto | undefined) {
    face = selected;
    skips = [];
    scaleFallback = false;
  }

  function saveStroke(sign: Sign, points: StrokePoint[], rate: number, target: FaceSummaryDto | undefined) {
    change(async () => {
      const { oToV } = await unwrap(commands.geomViewMap(store.sessionId));
      const inverse = invertMat3(oToV);
      const oriented = inverse && points.map((p) => {
        const mapped = mapViewToMask(inverse, p.u, p.v);
        return mapped && { u: mapped[0], v: mapped[1], pressure: p.pressure };
      });
      // The entire stroke belongs to one geometry; avoid joining across points outside frame O.
      if (!oriented || !oriented.every((p): p is StrokePoint => p !== null)) return;
      const layers = currentLayers();
      const old = layers.find((layer) => layer.type === "dnb_manual" && !layer.mask &&
        layer.params.skin_only !== false && layer.face_ref?.faceId === target?.faceId);
      const { x, y, w, h } = target?.bbox ?? {};
      const bbox = [x, y, w, h];
      const faceRef = target && bbox.every((v): v is number => typeof v === "number" && Number.isFinite(v))
        ? { faceId: target.faceId, bboxNorm: bbox.map((v) => Math.min(1, Math.max(0, v))) }
        : undefined;
      if (target && !old && !faceRef) return;
      const strokes = Array.isArray(old?.params.strokes) ? old.params.strokes : [];
      await unwrap(commands.retLayerUpsert(store.sessionId, {
        ...(old ? layerInput(old) : { type: "dnb_manual", faceRef }),
        params: { skin_only: true, strokes: [
          ...strokes, { sign, flow_pct: rate, radius: 0.02, feather: 80, pts: encodeStroke(oriented, longEdge) },
        ] },
      }));
    });
  }

  function toggleBrush(sign: Sign, key: ToolKey) {
    if (brush === sign) {
      setSkinTool?.(null);
      return;
    }
    let points: StrokePoint[] = [];
    let rate = flow;
    let target: FaceSummaryDto | undefined;
    function add(p: CanvasPointer) {
      const point = { u: p.u, v: p.v, pressure: p.pressure || points.at(-1)?.pressure || 1 };
      if (points.length === MAX_POINTS) points[MAX_POINTS - 1] = point;
      else points.push(point);
    }
    if (setSkinTool?.({
      id: "skin_dnb", toolKey: key, cursor: "crosshair",
      onPointerDown(p) { points = []; rate = flow; target = face; add(p); },
      onPointerMove(p) { if (points.length) add(p); },
      onPointerUp(p) {
        if (!points.length) return;
        add(p);
        saveStroke(sign, points, rate, target);
        points = [];
      },
      onPointerCancel() { points = []; },
      onKey: () => false,
      draw(ctx, toCss) {
        if (points.length < 2) return;
        ctx.save();
        ctx.strokeStyle = "white";
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(...toCss(points[0].u, points[0].v));
        for (const p of points.slice(1)) ctx.lineTo(...toCss(p.u, p.v));
        ctx.stroke();
        ctx.restore();
      },
      deactivate() { points = []; brush = undefined; },
    })) brush = sign;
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
</script>

{#snippet slider(key: ToolKey, value: number, min: number, max: number, step: number, commit: (value: number) => void)}
  <label>
    <span class="value">{tTool(key, "label")} <span aria-hidden="true">{number.format(value)}</span></span>
    <input type="range" {min} {max} {step} {value} aria-label={tTool(key, "label")}
      data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
      onchange={(e) => commit(e.currentTarget.valueAsNumber)}
      onkeydown={(e) => shiftRange(e, commit)} />
  </label>
{/snippet}

<section aria-label={tTool("retouch.skin.panel", "label")}>
  <FacePicker sessionId={store.sessionId} onface={selectFace} />
  <div class="row">
    <button type="button" aria-label={tTool("retouch.skin.smooth_off", "label")}
      data-help-key="retouch.skin.smooth_off" {@attach fromAction(help, (): HelpParams => "retouch.skin.smooth_off")} onclick={removeAuto}>
      {tTool("retouch.skin.smooth_off", "label")}
    </button>
    {#each levels as [level, key] (level)}
      <button type="button" aria-label={tTool(key, "label")} data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
        onclick={() => apply(level)}>{tTool(key, "label")}</button>
    {/each}
  </div>
  <BlemishReview {store} {face} {setSkinTool} />
  <SkinTone {store} {face} bind:notices={toneNotices} />
  <FeaturesPanel {store} {face} bind:notices={featureNotices} />
  <LiquifyPanel {store} {face} {imageSize} {setSkinTool} />
  {#if selectedLayer && settings}
    <label>
      <span>{tTool("retouch.skin.smooth_mode", "label")}</span>
      <select aria-label={tTool("retouch.skin.smooth_mode", "label")} value={mode}
        data-help-key="retouch.skin.smooth_mode" {@attach fromAction(help, (): HelpParams => "retouch.skin.smooth_mode")}
        onchange={(e) => edit({ mode: e.currentTarget.value })}>
        {#each modes as [value, key] (value)}
          <option {value}>{tTool(key, "label")}</option>
        {/each}
      </select>
    </label>
    {@render slider("retouch.skin.smooth_amount", Number(settings.amount), 0, 100, 1, (amount) => edit({ amount }))}
    {@render slider("retouch.skin.keep_texture", Number(settings.texture), 0, 100, 1, (texture) => edit({ texture }))}
    {#if mode === "freqsep"}
      {@render slider("retouch.skin.fs_low", Number(settings.fs_low), 0, 100, 1, (fs_low) => edit({ fs_low }))}
      {@render slider("retouch.skin.fs_high", Number(settings.fs_high), 0, 100, 1, (fs_high) => edit({ fs_high }))}
      {@render slider("retouch.skin.fs_radius", Number(settings.fs_radius), 0.5, 2, 0.05, (fs_radius) => edit({ fs_radius }))}
    {/if}
    {@render slider("retouch.skin.auto_db", Number(settings.dnb), 0, 100, 1, (dnb) => edit({ dnb }))}
    <label>
      <span>{tTool("retouch.skin.dnb_scale", "label")}</span>
      <select aria-label={tTool("retouch.skin.dnb_scale", "label")} value={settings.dnb_scale}
        data-help-key="retouch.skin.dnb_scale" {@attach fromAction(help, (): HelpParams => "retouch.skin.dnb_scale")}
        onchange={(e) => edit({ dnb_scale: e.currentTarget.value })}>
        {#each ["fine", "medium", "coarse"] as scale (scale)}
          <option value={scale}>{t(`common.skin.scale_${scale}`)}</option>
        {/each}
      </select>
    </label>
    {@render slider("retouch.skin.dnb_burn", Number(settings.dnb_burn), 0, 100, 1, (dnb_burn) => edit({ dnb_burn }))}
    {@render slider("retouch.skin.dnb_contour", Number(settings.dnb_contour), 0, 100, 1, (dnb_contour) => edit({ dnb_contour }))}
    <label class="row">
      <input type="checkbox" aria-label={tTool("retouch.skin.layer_enabled", "label")} checked={selectedLayer.enabled !== false}
        data-help-key="retouch.skin.layer_enabled" {@attach fromAction(help, (): HelpParams => "retouch.skin.layer_enabled")}
        onchange={(e) => edit({}, e.currentTarget.checked)} />
      {tTool("retouch.skin.layer_enabled", "label")}
    </label>
  {/if}
  <div class="row">
    {#each signs as [sign, key] (sign)}
      <button type="button" aria-label={tTool(key, "label")} data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
        aria-pressed={brush === sign} disabled={!setSkinTool || comparing} onclick={() => toggleBrush(sign, key)}>
        {tTool(key, "label")}
      </button>
    {/each}
  </div>
  {@render slider("retouch.skin.dnb_flow", flow, 0.5, 10, 0.5, (value) => (flow = value))}
  <div class="row">
    <button type="button" aria-label={tTool("retouch.skin.obs_view", "label")}
      data-help-key="retouch.skin.obs_view" {@attach fromAction(help, (): HelpParams => "retouch.skin.obs_view")} aria-pressed={observe}
      aria-disabled={observing} onclick={toggleObserve}>{tTool("retouch.skin.obs_view", "label")}</button>
    {#if toggleSkinCompare}
      <button type="button" aria-label={tTool("retouch.skin.compare", "label")}
        data-help-key="retouch.skin.compare" {@attach fromAction(help, (): HelpParams => "retouch.skin.compare")}
        aria-pressed={comparing} onclick={toggleSkinCompare}>{tTool("retouch.skin.compare", "label")}</button>
    {/if}
  </div>
  <div role="status">
    {#if observe}<div>{t("common.skin.observation_on")}</div>{/if}
    {#if settings?.mode === "ai"}<div>{t("common.skin.info_ai_unavailable")}</div>{/if}
    {#if scaleFallback}<div>{t("common.skin.info_scale_fallback")}</div>{/if}
    {#each skips as skip (skip)}<div>{t(skipKeys[skip])}</div>{/each}
    {#if error}<div>{t(error.messageKey, error.params ?? undefined)}</div>{/if}
  </div>
</section>

<style>
  section, label {
    display: grid;
    gap: var(--sp-1);
  }
  section {
    gap: var(--sp-2);
    padding-block: var(--sp-2);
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
  button, select {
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
  :is(button, select, input):focus-visible {
    outline: 2px solid currentColor;
    outline-offset: 2px;
  }
</style>
