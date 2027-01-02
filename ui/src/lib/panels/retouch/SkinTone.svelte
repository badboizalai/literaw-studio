<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { fromAction } from "svelte/attachments";
  import type { DevelopParamStore } from "../../develop/params/paramStore.svelte";
  import { help, type HelpParams } from "../../help/help.action";
  import { locale, t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { commands, type FaceSummaryDto, type IpcError, type ToneNoticeDto, type ToneNoticeReasonDto } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";

  type ToneLayerType = "skin_even" | "skin_redness" | "skin_tone";
  type TonePresetId = "keep" | "cool_white" | "warm_white" | "cream" | "honey";
  type ApplyTo = "all_skin" | "face_only";
  type Layer = {
    id: string;
    type: ToneLayerType;
    face_ref?: { faceId: string; bboxNorm?: number[] };
    ai?: unknown;
    mask?: { ref: string };
    params: Record<string, unknown>;
    opacity?: number;
    enabled?: boolean;
    auto?: boolean;
  };

  let { store, face, notices = $bindable([]) }: {
    store: DevelopParamStore;
    face?: FaceSummaryDto;
    notices?: ToneNoticeDto[];
  } = $props();

  const PRESET_KEYS = {
    keep: "retouch.skin.tone_keep",
    cool_white: "retouch.skin.cool_white",
    warm_white: "retouch.skin.warm_white",
    cream: "retouch.skin.tone_cream",
    honey: "retouch.skin.tone_honey",
  } as const satisfies Record<TonePresetId, ToolKey>;

  // Only presets that have passed Monk fairness and abbreviated BAP gates are offered for new selection.
  const RELEASED_PRESETS: readonly TonePresetId[] = ["keep"];

  const NOTICE_KEYS = {
    body_mask_unavailable: "common.retouch.info_body_mask_unavailable",
    ctx_blocked: "common.retouch.info_ctx_blocked",
    ai_low_confidence: "common.skin.info_low_confidence",
  } as const satisfies Record<ToneNoticeReasonDto, string>;

  const EVEN_DEFAULTS = { amount: 0, keep_flush: 40, body_match: 0 };
  const REDNESS_DEFAULTS = { amount: 0, keep_flush: 40 };
  const TONE_DEFAULTS = { preset: "keep" as TonePresetId, amount: 0, apply_to: "all_skin" as ApplyTo };

  const number = $derived(new Intl.NumberFormat(locale.current));
  const faceRef = $derived.by(() => {
    if (!face) return;
    const { x, y, w, h } = face.bbox;
    const bbox = [x, y, w, h];
    if (bbox.every((v): v is number => v !== null && Number.isFinite(v))) {
      return { faceId: face.faceId, bboxNorm: bbox.map((v) => Math.min(1, Math.max(0, v))) };
    }
  });

  let error = $state.raw<{ faceId: string; ipc: IpcError }>();
  let work = Promise.resolve();
  let closed = false;
  onDestroy(() => { closed = true; });

  function findLayer(params: DevelopParamStore, faceId: string, type: ToneLayerType): Layer | undefined {
    const layers = params.get("/retouch/layers");
    if (!Array.isArray(layers)) return undefined;
    return layers.find((layer): layer is Layer =>
      !!layer && typeof layer.id === "string" && layer.type === type &&
      layer.face_ref?.faceId === faceId && !!layer.params);
  }

  function isPreset(value: unknown): value is TonePresetId {
    return typeof value === "string" && Object.hasOwn(PRESET_KEYS, value);
  }

  function num(value: unknown, fallback: number): number {
    return typeof value === "number" && Number.isFinite(value) ? value : fallback;
  }

  function evenParams(layer: Layer | undefined) {
    return {
      amount: num(layer?.params?.amount, EVEN_DEFAULTS.amount),
      keep_flush: num(layer?.params?.keep_flush, EVEN_DEFAULTS.keep_flush),
      body_match: num(layer?.params?.body_match, EVEN_DEFAULTS.body_match),
    };
  }

  function rednessParams(layer: Layer | undefined) {
    return {
      amount: num(layer?.params?.amount, REDNESS_DEFAULTS.amount),
      keep_flush: num(layer?.params?.keep_flush, REDNESS_DEFAULTS.keep_flush),
    };
  }

  function toneParams(layer: Layer | undefined) {
    const preset = isPreset(layer?.params?.preset) ? layer.params.preset : TONE_DEFAULTS.preset;
    const apply_to: ApplyTo = layer?.params?.apply_to === "face_only" ? "face_only" : TONE_DEFAULTS.apply_to;
    return {
      preset,
      amount: num(layer?.params?.amount, TONE_DEFAULTS.amount),
      apply_to,
    };
  }

  function mergeNotices(faceId: string, incoming: readonly ToneNoticeDto[] | undefined) {
    const kept = notices.filter((notice) => notice.faceId !== faceId);
    const next = [...kept, ...(incoming ?? [])];
    // The status list is keyed by face + reason, so duplicates must go.
    notices = next.filter((notice, i) =>
      next.findIndex((other) => other.faceId === notice.faceId && other.reason === notice.reason) === i);
  }

  function upsert(type: ToneLayerType, buildParams: (layer: Layer | undefined) => Record<string, unknown>) {
    const target = faceRef;
    const session = store;
    if (!target) return work;
    work = work.then(async () => {
      if (closed || store !== session) return;
      error = undefined;
      const layer = findLayer(session, target.faceId, type);
      const result = await unwrap(commands.retLayerUpsert(session.sessionId, {
        id: layer?.id,
        type,
        faceRef: target,
        ai: layer?.ai,
        maskRef: layer?.mask?.ref,
        opacity: layer?.opacity,
        enabled: layer?.enabled,
        params: buildParams(layer),
      }));
      if (!closed && store === session) {
        mergeNotices(target.faceId, result.toneNotices);
        await session.load();
      }
    }).catch((cause) => {
      if (!closed && store === session) {
        error = { faceId: target.faceId, ipc: cause instanceof LiteRawError ? cause.ipc : normalizeError(cause) };
      }
    });
    return work;
  }

  async function commitRange(input: HTMLInputElement, commit: (value: number) => Promise<void>, confirmed: () => number) {
    const next = input.valueAsNumber;
    await commit(next);
    await tick();
    if (input.isConnected && input.valueAsNumber === next) input.valueAsNumber = confirmed();
    input.setAttribute("aria-valuetext", number.format(input.valueAsNumber));
  }

  function shiftRange(event: KeyboardEvent & { currentTarget: HTMLInputElement }, commit: (input: HTMLInputElement) => void) {
    const direction = ["ArrowRight", "ArrowUp"].includes(event.key) ? 1
      : ["ArrowLeft", "ArrowDown"].includes(event.key) ? -1 : 0;
    if (!event.shiftKey || !direction) return;
    event.preventDefault();
    const input = event.currentTarget;
    if (direction > 0) input.stepUp(10);
    else input.stepDown(10);
    input.setAttribute("aria-valuetext", number.format(input.valueAsNumber));
    commit(input);
  }
</script>

{#snippet slider(key: ToolKey, read: () => number, write: (value: number) => Promise<void>)}
  {const value = $derived(read())}
  <label class="slider">
    <span>{tTool(key, "label")} <span aria-hidden="true">{number.format(value)}</span></span>
    <input type="range" min={0} max={100} step={1} {value}
      aria-label={tTool(key, "label")} aria-valuetext={number.format(value)}
      data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
      oninput={(event) => event.currentTarget.setAttribute("aria-valuetext", number.format(event.currentTarget.valueAsNumber))}
      onchange={(event) => void commitRange(event.currentTarget, write, read)}
      onkeydown={(event) => shiftRange(event, (input) => void commitRange(input, write, read))} />
  </label>
{/snippet}

{#if faceRef}
  {#key faceRef.faceId}
    {const evenLayer = $derived(findLayer(store, faceRef.faceId, "skin_even"))}
    {const rednessLayer = $derived(findLayer(store, faceRef.faceId, "skin_redness"))}
    {const toneLayer = $derived(findLayer(store, faceRef.faceId, "skin_tone"))}
    {const even = $derived(evenParams(evenLayer))}
    {const redness = $derived(rednessParams(rednessLayer))}
    {const tone = $derived(toneParams(toneLayer))}
    {const savedUnreleased = $derived(!RELEASED_PRESETS.includes(tone.preset) ? tone.preset : undefined)}
    {const faceNotices = $derived(notices.filter((notice) => notice.faceId === faceRef.faceId))}

    <fieldset>
      <legend data-help-key="retouch.skin.even_tone" {@attach fromAction(help, (): HelpParams => "retouch.skin.even_tone")}>
        {tTool("retouch.skin.even_tone", "label")}
      </legend>
      {@render slider("retouch.skin.even_amount", () => even.amount,
        (amount) => upsert("skin_even", (layer) => ({ ...evenParams(layer), amount })))}
      {@render slider("retouch.skin.even_keep_flush", () => even.keep_flush,
        (keep_flush) => upsert("skin_even", (layer) => ({ ...evenParams(layer), keep_flush })))}
      {@render slider("retouch.skin.even_body_match", () => even.body_match,
        (body_match) => upsert("skin_even", (layer) => ({ ...evenParams(layer), body_match })))}
    </fieldset>

    <fieldset>
      <legend data-help-key="retouch.skin.redness" {@attach fromAction(help, (): HelpParams => "retouch.skin.redness")}>
        {tTool("retouch.skin.redness", "label")}
      </legend>
      {@render slider("retouch.skin.redness_amount", () => redness.amount,
        (amount) => upsert("skin_redness", (layer) => ({ ...rednessParams(layer), amount })))}
      {@render slider("retouch.skin.redness_keep_flush", () => redness.keep_flush,
        (keep_flush) => upsert("skin_redness", (layer) => ({ ...rednessParams(layer), keep_flush })))}
    </fieldset>

    <fieldset>
      <legend>{tTool("retouch.skin.tone_preset", "label")}</legend>
      <div class="presets" role="radiogroup" aria-label={tTool("retouch.skin.tone_preset", "label")}
        data-help-key="retouch.skin.tone_preset" {@attach fromAction(help, (): HelpParams => "retouch.skin.tone_preset")}>
        {#each RELEASED_PRESETS as preset (preset)}
          {const key = PRESET_KEYS[preset]}
          <label class="preset">
            <input type="radio" name={`skin-tone-${faceRef.faceId}`} value={preset}
              checked={tone.preset === preset}
              aria-label={tTool(key, "label")}
              data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
              onchange={() => void upsert("skin_tone", (layer) => ({ ...toneParams(layer), preset }))} />
            <span>{tTool(key, "label")}</span>
          </label>
        {/each}
      </div>
      {#if savedUnreleased}
        {const savedKey = $derived(PRESET_KEYS[savedUnreleased])}
        <div class="saved-preset" data-help-key={savedKey} {@attach fromAction(help, (): HelpParams => savedKey)}>
          {tTool(savedKey, "label")}
        </div>
      {/if}
      {@render slider("retouch.skin.tone_amount", () => tone.amount,
        (amount) => upsert("skin_tone", (layer) => ({ ...toneParams(layer), amount })))}
      <label class="select">
        <span>{tTool("retouch.skin.tone_apply_to", "label")}</span>
        <select aria-label={tTool("retouch.skin.tone_apply_to", "label")} value={tone.apply_to}
          data-help-key="retouch.skin.tone_apply_to" {@attach fromAction(help, (): HelpParams => "retouch.skin.tone_apply_to")}
          onchange={(event) => {
            const apply_to: ApplyTo = event.currentTarget.value === "face_only" ? "face_only" : "all_skin";
            void upsert("skin_tone", (layer) => ({ ...toneParams(layer), apply_to }));
          }}>
          <option value="all_skin">{t("common.retouch.tone_all_skin")}</option>
          <option value="face_only">{t("common.retouch.tone_face_only")}</option>
        </select>
      </label>
    </fieldset>

    <div role="status">
      {#each faceNotices as notice (`${notice.faceId}:${notice.reason}`)}
        <div>{t(NOTICE_KEYS[notice.reason])}</div>
      {/each}
    </div>
    {#if error?.faceId === faceRef.faceId}
      <div role="alert">{t(error.ipc.messageKey, error.ipc.params ?? undefined)}</div>
    {/if}
  {/key}
{/if}

<style>
  fieldset, .slider, .select {
    display: grid;
    gap: var(--sp-1);
    min-inline-size: 0;
  }
  fieldset {
    margin: 0;
    padding: var(--sp-2);
    border: 1px solid var(--border);
  }
  .slider > span {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-1);
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .preset {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .saved-preset {
    font-weight: 600;
  }
  select {
    color: var(--text-primary);
    background: var(--bg-elevated);
    border: 1px solid currentColor;
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
  }
  :is(input, select):focus-visible {
    outline: 2px solid currentColor;
    outline-offset: 2px;
  }
</style>
