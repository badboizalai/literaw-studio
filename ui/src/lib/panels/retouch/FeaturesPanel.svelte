<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { fromAction } from "svelte/attachments";
  import type { DevelopParamStore } from "../../develop/params/paramStore.svelte";
  import { help, type HelpParams } from "../../help/help.action";
  import { locale, t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { commands, type FaceSummaryDto, type FeatureLayerDto, type FeatureNoticeDto, type FeatureSkipDto, type IpcError } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";

  let { store, face, notices = $bindable([]) }: {
    store: DevelopParamStore;
    face?: FaceSummaryDto;
    notices?: FeatureNoticeDto[];
  } = $props();

  const groups = [
    { type: "eye_enhance", label: "common.features.eyes", sliders: [
      ["brighten", "retouch.face.eye_brighten", 0],
      ["vessel", "retouch.face.eye_redness", 0],
      ["detail", "retouch.face.eye_enhance", 0],
    ] },
    { type: "teeth_whiten", label: "common.features.teeth", sliders: [
      ["amount", "retouch.face.teeth_whiten", 0],
    ] },
    { type: "lip_color", label: "retouch.face.lips_color.label", sliders: [
      ["saturation", "retouch.face.lips_saturation", -100],
      ["hue", "retouch.face.lips_hue", -100],
      ["gloss", "retouch.face.lips_gloss", 0],
    ] },
  ] as const;
  const infoKeys = {
    teeth_not_visible: "retouch.face.info_teeth_not_visible.label",
    ai_low_confidence: "retouch.face.info_low_confidence.label",
    face_profile: "retouch.face.info_face_profile.label",
    face_too_small: "retouch.face.info_face_too_small.label",
  } as const satisfies Record<FeatureSkipDto, string>;

  type Layer = {
    id: string; type: FeatureLayerDto; face_ref?: { faceId: string };
    params: Record<string, number>; opacity?: number; enabled?: boolean; auto?: boolean;
  };
  const layersFor = (params: DevelopParamStore, faceId: string, type: FeatureLayerDto): Layer[] => {
    const layers = params.get("/retouch/layers");
    return Array.isArray(layers) ? layers.filter((layer) =>
      layer?.type === type && layer.face_ref?.faceId === faceId && typeof layer.id === "string") : [];
  };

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

  function edit(group: typeof groups[number], layerId: string | undefined, changes: { params?: Record<string, number>; opacity?: number; enabled?: boolean }) {
    const target = faceRef;
    const session = store;
    if (!target) return work;
    work = work.then(async () => {
      if (closed || store !== session) return;
      error = undefined;
      const layers = layersFor(session, target.faceId, group.type);
      const layer = layerId ? layers.find((entry) => entry.id === layerId) : layers[0];
      if (layerId && !layer) return;
      const params = Object.fromEntries(group.sliders.map(([param]) => [param, layer?.params?.[param] ?? 0]));
      const result = await unwrap(commands.retLayerUpsert(session.sessionId, {
        id: layer?.id, type: group.type, faceRef: target, params: { ...params, ...changes.params },
        enabled: changes.enabled ?? layer?.enabled, opacity: changes.opacity ?? layer?.opacity,
      }));
      if (!closed && store === session) {
        notices = [...notices.filter((notice) => notice.faceId !== target.faceId || notice.type !== group.type),
          ...result.featureNotices];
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
    // Refused/skipped writes can return the same snapshot, so Svelte has no new value to apply.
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

{#snippet slider(key: ToolKey, min: number, read: () => number, write: (value: number) => Promise<void>)}
  {const value = $derived(read())}
  <label class="slider">
    <span>{tTool(key, "label")} <span aria-hidden="true">{number.format(value)}</span></span>
    <input type="range" {min} max={100} step={1} {value}
      aria-label={tTool(key, "label")} aria-valuetext={number.format(value)}
      data-help-key={key} {@attach fromAction(help, (): HelpParams => key)}
      oninput={(event) => event.currentTarget.setAttribute("aria-valuetext", number.format(event.currentTarget.valueAsNumber))}
      onchange={(event) => void commitRange(event.currentTarget, write, read)}
      onkeydown={(event) => shiftRange(event, (input) => void commitRange(input, write, read))} />
  </label>
{/snippet}

{#if faceRef}
  {#key faceRef.faceId}
    {#each groups as group (group.type)}
      {const layers = $derived(layersFor(store, faceRef.faceId, group.type))}
      {const notice = $derived(notices.find((notice) => notice.faceId === faceRef?.faceId && notice.type === group.type))}
      <fieldset>
        <legend>{t(group.label)}</legend>
        {#each layers.length ? layers : [undefined] as layer, index (index === 0 ? "" : layer?.id)}
          {const name = $derived(layers.length > 1
            ? t(layer?.auto ? "common.features.auto_layer" : "common.features.manual_layer", { index: index + 1 })
            : undefined)}
          <div class="layer" role={name ? "group" : undefined} aria-label={name}>
            {#if name}<strong>{name}</strong>{/if}
            {#each group.sliders as [param, key, min] (param)}
              {@render slider(key, min, () => layer?.params?.[param] ?? 0, (value) => edit(group, layer?.id, { params: { [param]: value } }))}
            {/each}
            {#if layer}
              {@render slider("retouch.face.layer_opacity", 0, () => layer.opacity ?? 100, (opacity) => edit(group, layer?.id, { opacity }))}
              <label>
                <input type="checkbox" checked={layer.enabled !== false} aria-label={tTool("retouch.face.layer_enabled", "label")}
                  data-help-key="retouch.face.layer_enabled" {@attach fromAction(help, (): HelpParams => "retouch.face.layer_enabled")}
                  onchange={async (event) => {
                    const input = event.currentTarget;
                    const enabled = input.checked;
                    await edit(group, layer?.id, { enabled });
                    await tick();
                    if (input.isConnected && input.checked === enabled) input.checked = layer?.enabled !== false;
                  }} />
                {tTool("retouch.face.layer_enabled", "label")}
              </label>
            {/if}
          </div>
        {/each}
        <div role="status">{#if notice}{t(infoKeys[notice.reason])}{/if}</div>
      </fieldset>
    {/each}
    {#if error?.faceId === faceRef.faceId}
      <div role="alert">{t(error.ipc.messageKey, error.ipc.params ?? undefined)}</div>
    {/if}
  {/key}
{/if}

<style>
  fieldset, .layer, .slider {
    display: grid;
    gap: var(--sp-1);
    min-inline-size: 0;
  }
  fieldset {
    margin: 0;
    padding: var(--sp-2);
    border: 1px solid var(--border);
  }
  .layer + .layer {
    border-top: 1px solid var(--border);
    padding-top: var(--sp-2);
  }
  .slider > span {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-1);
  }
  input:focus-visible {
    outline: 2px solid currentColor;
    outline-offset: 2px;
  }
</style>
