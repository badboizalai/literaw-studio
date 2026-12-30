<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { onDestroy } from "svelte";
  import type { default as ImageCanvasComponent, CompareAction } from "../../canvas/ImageCanvas.svelte";
  import ZoomControls, { type ZoomAction } from "../../canvas/ZoomControls.svelte";
  import type { FrameMeta } from "../../canvas/frames";
  import { CanvasToolHost } from "../../canvas/tools/CanvasToolHost";
  import type { ViewTransform } from "../../canvas/transform";
  import { sendViewport } from "../../canvas/viewportSync";
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
  import { commands, type HslChannel } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import { showIpcError } from "../../shell/hosts/showIpcError";
  import type { ParamCommitter } from "../params/commit";
  import { createHslTat } from "../tools/HslTat";
  import { createWbPicker } from "../tools/WbPicker";
  import EmbeddedCrossfade from "./EmbeddedCrossfade.svelte";
  import type { OpenedImage } from "./openImage";

  let { ImageCanvas, image, imageId, visible, committer, onready }: {
    ImageCanvas: typeof ImageCanvasComponent;
    image: OpenedImage;
    imageId: string;
    visible: boolean;
    committer?: ParamCommitter;
    onready: () => void;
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
        {imageId} {imageW} {imageH} {tools} bind:view onpresent={presented} />
    </EmbeddedCrossfade>
  </div>
  <div class="toolbar">
    <ZoomControls bind:this={zoom} sessionId={image.sessionId} bind:view {surface} {tools} send={sendViewport} />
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
  .surface { min-width: 0; }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1);
    background: var(--bg-panel);
  }
</style>
