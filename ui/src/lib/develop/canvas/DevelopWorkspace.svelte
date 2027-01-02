<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { zoomShortcuts } from "../../canvas/ZoomControls.svelte";
  import type { CanvasTool } from "../../canvas/tools/CanvasToolHost";
  import { t, tTool } from "../../i18n";
  import { commands, type IpcError, type ParamMeta } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import { HealController } from "../../panels/retouch/heal/heal.svelte";
  import { showIpcError } from "../../shell/hosts/showIpcError";
  import { DEFAULT_SHORTCUTS, type ShortcutAction } from "../../shell/registry/shortcuts";
  import { ParamCommitter } from "../params/commit";
  import { DevelopParamStore } from "../params/paramStore.svelte";
  import type { CropControls } from "../tools/CropTool";
  import DevelopCanvas from "./DevelopCanvas.svelte";
  import { openImage, type OpenedImage } from "./openImage";

  type PanelState = {
    store: DevelopParamStore; catalog: ParamMeta[]; committer: ParamCommitter; crop: CropControls; heal: HealController;
    imageId: string; longEdge: number; imageSize: { width: number; height: number }; setSkinTool: (tool: CanvasTool | null) => boolean; toggleSkinCompare: () => void;
  };
  let { canvasModule, request, visible, register, ondevelop, onzoom, retouch = false }: {
    canvasModule: typeof import("../../canvas/ImageCanvas.svelte");
    request?: { imageId: string };
    visible: boolean;
    register: (actions: ShortcutAction[]) => void;
    ondevelop: (panel: PanelState | undefined) => void;
    onzoom?: (scale: number | undefined) => void;
    retouch?: boolean;
  } = $props();

  let image = $state.raw<OpenedImage>();
  let failure = $state.raw<IpcError>();
  let canvas = $state.raw<DevelopCanvas>();
  let panel = $state.raw<PanelState>();
  let ready = $state(false);
  const cropOptions = $state({ grid: true, constrain: true });
  const crop: CropControls = {
    get active() { return canvas?.cropState().active ?? null; },
    get frame() { return canvas?.cropState().frame; },
    options: cropOptions,
    setOption: (option, on) => { cropOptions[option] = on; },
    toggle: (id) => canvas?.toggleCrop(id),
  };
  let owned: OpenedImage | undefined;
  let work = Promise.resolve();

  function report(error: unknown) {
    showIpcError(error instanceof LiteRawError ? error.ipc : normalizeError(error));
  }

  $effect(() => {
    const wanted = request;
    if (!wanted) return;
    let obsolete = false;
    image = undefined;
    failure = undefined;
    panel = undefined;
    ready = false;
    ondevelop(undefined);

    function failed(error: IpcError) {
      if (obsolete) return;
      failure = error;
      image = undefined;
      ondevelop(undefined);
    }

    // Serialize opens and closes so a late reply cannot close a newer session of the same image.
    work = work.then(async () => {
      if (obsolete) return;
      const previous = owned;
      owned = undefined;
      await previous?.close().catch(report);
      if (obsolete) return;
      const next = await openImage(wanted.imageId, failed);
      if (obsolete) return next.close().catch(report);
      owned = next;
      if (failure) return;
      image = next;
      if (next.readonly) return;
      void unwrap(commands.devParamCatalog(next.sessionId)).then(async (catalog) => {
        if (obsolete) return;
        const store = new DevelopParamStore(next.sessionId, catalog);
        await store.load();
        if (!obsolete) panel = {
          store, catalog, committer: new ParamCommitter(store), crop, heal: new HealController(next.sessionId),
          imageId: wanted.imageId, longEdge: Math.max(next.meta.width ?? 1, next.meta.height ?? 1, 1),
          imageSize: { width: next.meta.width || 1, height: next.meta.height || 1 },
          setSkinTool: (tool) => canvas?.setSkinTool(tool) ?? false,
          toggleSkinCompare: () => canvas?.compare("split"),
        };
      }).catch((error) => { if (!obsolete) report(error); });
    }).catch((error) => failed(error instanceof LiteRawError ? error.ipc : normalizeError(error)));
    return () => { obsolete = true; };
  });

  $effect(() => { if (ready && panel && !failure) ondevelop(panel); });
  onDestroy(() => { void work.then(() => owned?.close()).catch(report); });

  onMount(() => {
    const module = () => (!visible ? "library" : retouch ? "retouch" : "edit");
    const clipping = DEFAULT_SHORTCUTS.find((action) => action.actionId === "view.clipping")!;
    const heal = (actionId: string, key: string, toolKey: string, run: (heal: HealController) => void): ShortcutAction => ({
      actionId, keys: [key], scope: "retouch", toolKey,
      enabledWhen: () => ready && !!panel, run: () => panel && run(panel.heal),
    });
    register([
      heal("retouch.heal.spot", "KeyH", "retouch.heal.spot", (h) => h.toggle("heal")),
      heal("retouch.heal.clone", "KeyC", "retouch.heal.clone", (h) => h.toggle("clone")),
      heal("retouch.heal.remove", "KeyR", "retouch.heal.remove", (h) => h.toggle("remove")),
      heal("retouch.heal.smaller", "BracketLeft", "retouch.heal.size", (h) => h.resize(-1)),
      heal("retouch.heal.larger", "BracketRight", "retouch.heal.size", (h) => h.resize(1)),
      ...canvasModule.compareShortcuts(() => canvas && { act: canvas.compare }, module),
      ...zoomShortcuts(() => canvas && { act: canvas.changeZoom }, module),
      { ...clipping, enabledWhen: () => !!canvas, run: () => canvas?.toggleClipping() },
      { actionId: "edit.wb.picker", keys: ["KeyW"], scope: "edit", toolKey: "edit.wb.picker",
        enabledWhen: () => ready && !!panel, run: () => canvas?.toggleWb() },
      { actionId: "edit.crop.tool", keys: ["Shift+KeyC"], scope: "edit", toolKey: "edit.crop.tool",
        enabledWhen: () => ready && !!panel, run: () => canvas?.toggleCrop("crop") },
    ]);
  });
</script>

{#if failure}
  <p class="message" role="alert">{t(failure.messageKey, failure.params ?? undefined)}</p>
{:else if image && request}
  {#key image.sessionId}
    <DevelopCanvas bind:this={canvas} {image} imageId={request.imageId} {visible}
      ImageCanvas={canvasModule.default} store={panel?.store} committer={panel?.committer} {cropOptions}
      onready={() => (ready = true)} {onzoom} {retouch} heal={panel?.heal} />
  {/key}
{:else if request}
  <p class="message" role="status">{tTool("view.status.loading_raw", "label")}</p>
{:else}
  <p class="message">{t("common.canvas.empty")}</p>
{/if}

<style>
  .message {
    display: grid;
    place-content: center;
    height: 100%;
    margin: 0;
    padding: var(--sp-3);
    text-align: center;
  }
</style>
