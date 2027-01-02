<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { onDestroy, untrack } from "svelte";
  import type { default as ImageCanvasComponent, CompareAction } from "../../canvas/ImageCanvas.svelte";
  import { compareStore } from "../../canvas/compare/compareStore.svelte";
  import ZoomControls, { type ZoomAction } from "../../canvas/ZoomControls.svelte";
  import type { FrameMeta } from "../../canvas/frames";
  import { CanvasToolHost, type CanvasTool } from "../../canvas/tools/CanvasToolHost";
  import type { ViewTransform } from "../../canvas/transform";
  import { sendViewport } from "../../canvas/viewportSync";
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
  import { commands, type HslChannel } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import type { HealController } from "../../panels/retouch/heal/heal.svelte";
  import HealOverlay from "../../panels/retouch/heal/HealOverlay.svelte";
  import { createHealTool } from "../../panels/retouch/heal/healTool";
  import { showIpcError } from "../../shell/hosts/showIpcError";
  import type { ParamCommitter } from "../params/commit";
  import type { DevelopParamStore } from "../params/paramStore.svelte";
  import { createCropTool, createStraightenTool, type CropControls, type CropRect } from "../tools/CropTool";
  import { createHslTat } from "../tools/HslTat";
  import { createWbPicker } from "../tools/WbPicker";
  import EmbeddedCrossfade from "./EmbeddedCrossfade.svelte";
  import type { OpenedImage } from "./openImage";

  let { ImageCanvas, image, imageId, visible, store, committer, cropOptions, onready, onzoom, heal, retouch = false }: {
    ImageCanvas: typeof ImageCanvasComponent;
    image: OpenedImage;
    imageId: string;
    visible: boolean;
    store?: DevelopParamStore;
    committer?: ParamCommitter;
    cropOptions: CropControls["options"];
    onready: () => void;
    onzoom?: (scale: number | undefined) => void;
    heal?: HealController;
    retouch?: boolean;
  } = $props();

  const tools = new CanvasToolHost();
  let tool = $state.raw(tools.active);
  const unsubscribe = tools.subscribe((next) => { tool = next; });
  onDestroy(() => {
    unsubscribe();
    tools.deactivate();
  });
  $effect(() => { if (!visible) tools.deactivate(); });

  let surface = $state<HTMLElement>();
  let canvas = $state.raw<ImageCanvasComponent>();
  let zoom = $state.raw<ZoomControls>();
  let view = $state.raw<ViewTransform>();
  let settled = $state.raw<FrameMeta>();
  // ChannelRaw reports the pyramid level and its post-geometry dimensions.
  const scale = $derived(2 ** (settled?.level ?? 0));
  const imageW = $derived(settled ? settled.w * scale : (image.meta.width || 1));
  const imageH = $derived(settled ? settled.h * scale : (image.meta.height || 1));
  const embedded = $derived(image.previewInit.embeddedJpegUrl.replace(/^literaw:\/\/preview\//, () =>
    `${convertFileSrc("preview", "literaw")}/`));
  const CHANNELS = [["h", "edit.hsl.hue"], ["s", "edit.hsl.saturation"], ["l", "edit.hsl.luminance"]] as const;
  let channel = $state<HslChannel>("h");

  function presented(frame: FrameMeta) {
    if (!frame.final) return;
    const first = !settled;
    settled = frame;
    if (first) onready();
  }

  const long = $derived(Math.max(image.meta.width || imageW, image.meta.height || imageH));
  const compareState = $derived(compareStore.get(imageId));
  let handles = $state.raw<HealOverlay>();
  // REQ-M06-19: in Retouch, Before is the photo without retouching.
  $effect(() => { if (retouch) untrack(() => compareState).base = "pre_retouch"; });
  $effect(() => { if (settled && heal) return untrack(() => heal.connect()); });
  $effect(() => { if (!retouch && heal) heal.mode = null; });
  $effect(() => {
    const mode = retouch && settled ? heal?.mode : null;
    untrack(() => {
      if (!mode || !heal) {
        if (tools.active?.id === "heal") tools.deactivate();
        return;
      }
      tools.activate(createHealTool({
        heal, mode, host: tools, long: () => long,
        size: () => ({ width: imageW, height: imageH }),
        onfocushandles: () => handles?.focusFirst() ?? false,
      }));
    });
  });
  $effect(() => {
    void [heal?.brush, heal?.source];
    tools.requestDraw();
  });
  $effect(() => {
    if (!retouch || compareState.mode !== "off" || compareState.peek) {
      if (tools.active?.id === "skin_dnb" || tools.active?.id === "liquify") tools.deactivate();
    }
  });

  export function setSkinTool(next: CanvasTool | null): boolean {
    if (!next) {
      if (tools.active?.id === "skin_dnb" || tools.active?.id === "liquify") tools.deactivate();
      return false;
    }
    if (!retouch || !settled || compareState.mode !== "off" || compareState.peek) return false;
    if (heal) heal.mode = null;
    tools.activate({
      ...next,
      onPointerMove: (p) => { next.onPointerMove(p); tools.requestDraw(); },
      onPointerUp: (p) => { next.onPointerUp(p); tools.requestDraw(); },
      onPointerCancel: () => { next.onPointerCancel?.(); tools.requestDraw(); },
    });
    return true;
  }

  export function compare(action: CompareAction) { canvas?.act(action); }
  export function changeZoom(action: ZoomAction) { zoom?.act(action); }
  export function toggleClipping() { canvas?.toggleClipping(); }

  export function toggleWb() {
    if (!committer || !settled) return;
    if (tools.active?.id === "wb_picker") return tools.deactivate();
    const sessionId = image.sessionId;
    const sourceSize = () => ({ width: image.meta.width || imageW, height: image.meta.height || imageH });
    const picker = createWbPicker({ sessionId, committer, host: tools, imageSize: sourceSize });
    let pick = 0;
    tools.activate({
      ...picker,
      async onPointerDown(p) {
        const frame = settled;
        if (!frame) return;
        const current = ++pick;
        try {
          // The sampling command maps L0 view coordinates through geometry and lens to full-res source.
          const xView = Math.min(Math.max(p.u * imageW, 0), Math.max(0, imageW - 0.001));
          const yView = Math.min(Math.max(p.v * imageH, 0), Math.max(0, imageH - 0.001));
          const { sourceXy: [x, y] } = await unwrap(commands.devColorSample(sessionId, xView, yView, 0));
          if (current !== pick || x === null || y === null) return;
          const { width, height } = sourceSize();
          picker.onPointerDown({ ...p, u: x / width, v: y / height });
          picker.onPointerMove(p); // draw the reticle in view coordinates
        } catch (error) {
          if (current === pick) showIpcError(error instanceof LiteRawError ? error.ipc : normalizeError(error));
        }
      },
      deactivate() {
        pick++;
        picker.deactivate?.();
      },
    });
  }

  const geometry = (leaf: string) => store?.get(`/geometry/${leaf}`);
  const storedCrop = $derived<CropRect>({
    x: (geometry("crop/x") ?? 0) as number,
    y: (geometry("crop/y") ?? 0) as number,
    w: (geometry("crop/w") ?? 1) as number,
    h: (geometry("crop/h") ?? 1) as number,
  });
  const cropAngle = $derived((geometry("crop/angle") ?? 0) as number);
  let draggedCrop = $state.raw<CropRect | null>(null);
  // Frame P: the whole photo as displayed, after the user's quarter turns.
  const frameP = $derived.by(() => {
    const [width, height] = [image.meta.width || imageW, image.meta.height || imageH];
    return (geometry("rotate") as number) % 180 ? { width: height, height: width } : { width, height };
  });
  const uncropped = $derived({ ...frameP, crop: draggedCrop ?? storedCrop, angle: cropAngle });

  // REQ-U04-19: the core renders frame P while a crop tool is on. In order, so the last call wins.
  const wantsUncropped = $derived(!!tool?.wantsUncropped);
  let framing = Promise.resolve();
  function setUncropped(sessionId: string, on: boolean) {
    framing = framing.then(async () => {
      await unwrap(commands.geomSetUncropped(sessionId, on));
    }).catch(console.warn);
  }
  $effect(() => {
    if (!wantsUncropped) return;
    const { sessionId } = image;
    setUncropped(sessionId, true);
    return () => setUncropped(sessionId, false);
  });
  $effect(() => {
    void cropOptions.grid;
    tools.requestDraw();
  });

  export function cropState(): Pick<CropControls, "active" | "frame"> {
    const id = tool?.id;
    return {
      active: id === "crop" || id === "straighten" ? id : null,
      frame: store && committer && settled ? frameP : undefined,
    };
  }

  export function toggleCrop(id: "crop" | "straighten") {
    if (!committer || !store || !settled) return;
    if (tools.active?.id === id) return tools.deactivate();
    const create = id === "crop" ? createCropTool : createStraightenTool;
    tools.activate(create({
      sessionId: image.sessionId,
      committer,
      host: tools,
      frame: () => frameP,
      crop: () => storedCrop,
      angle: () => cropAngle,
      aspect: () => geometry("crop/aspect"),
      constrain: () => cropOptions.constrain,
      grid: () => cropOptions.grid,
      onpreview: (crop) => { draggedCrop = crop; },
    }));
  }

  function toggleTat() {
    if (!committer || !settled) return;
    if (tools.active?.id === "hsl_tat") return tools.deactivate();
    tools.activate(createHslTat({
      sessionId: image.sessionId,
      committer,
      host: tools,
      channel: () => channel,
      imageSize: () => ({ width: imageW, height: imageH }),
    }));
  }
</script>

<div class="develop-canvas">
  <div class="surface" bind:this={surface}>
    <EmbeddedCrossfade {embedded} ready={!!settled}>
      <ImageCanvas bind:this={canvas} sessionId={image.sessionId} source={image.source}
        {imageId} {imageW} {imageH} {tools} {uncropped} {retouch} bind:view onpresent={presented} />
    </EmbeddedCrossfade>
    {#if retouch && heal && view && compareState.mode === "off" && !compareState.peek}
      <HealOverlay bind:this={handles} {heal} {view} {long}
        onleave={() => surface?.querySelector<HTMLElement>("canvas.tools")?.focus()} />
    {/if}
  </div>
  <div class="toolbar">
    <ZoomControls bind:this={zoom} sessionId={image.sessionId} bind:view {surface} {tools} send={sendViewport} {onzoom} />
    <button type="button" data-help-key="edit.wb.picker" use:help={{ key: "edit.wb.picker", shortcut: ["W"] }}
      aria-pressed={tool?.id === "wb_picker"} disabled={!settled || !committer} onclick={toggleWb}>
      {tTool("edit.wb.picker", "label")}
    </button>
    <button type="button" data-help-key="edit.hsl.tat" use:help={"edit.hsl.tat"}
      aria-pressed={tool?.id === "hsl_tat"} disabled={!settled || !committer} onclick={toggleTat}>
      {tTool("edit.hsl.tat", "label")}
    </button>
    <select data-help-key="edit.hsl.tat" use:help={"edit.hsl.tat"} aria-label={tTool("edit.hsl.tat", "label")}
      disabled={tool?.id !== "hsl_tat"} bind:value={channel}>
      {#each CHANNELS as [value, key] (value)}
        <option {value}>{tTool(key, "label")}</option>
      {/each}
    </select>
  </div>
</div>

<style>
  .develop-canvas {
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    height: 100%;
  }
  .surface { position: relative; min-width: 0; }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1);
    background: var(--bg-panel);
  }
</style>
