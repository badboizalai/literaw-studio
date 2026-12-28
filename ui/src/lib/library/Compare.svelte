<!-- 2–4 images side by side with synced zoom and pan (SPEC-U02 REQ-U02-18, flag `library-compare`). -->
<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { help } from "../help/help.action";
  import { tTool } from "../i18n";
  import type { ImageSummary_Serialize } from "../ipc/bindings";
  import Badges from "./Badges.svelte";

  let { items, focus, onfocus, onclose }: {
    items: readonly ImageSummary_Serialize[];
    focus: number;
    onfocus: (index: number) => void;
    onclose: () => void;
  } = $props();

  // shortcut: 100 % is of the 2560 px preview the host serves (LOUPE_EDGE), not of a larger embedded JPEG.
  const EDGE = 2560;
  const STEP = 10; // Shift+arrow pan, in percent of a pane on screen

  // One view for every pane, so they cannot drift apart. x and y are percent of a pane.
  let view = $state.raw({ zoom: 1, x: 0, y: 0 });
  let root = $state<HTMLElement>();
  onMount(() => root?.focus());

  const clamp = (v: number, limit: number) => Math.max(-limit, Math.min(limit, v));
  function set(zoom: number, x: number, y: number) {
    const limit = 50 * (1 - 1 / zoom);
    view = { zoom, x: clamp(x, limit), y: clamp(y, limit) };
  }

  /** Zoom at which one preview pixel of the focused pane is one screen pixel. */
  function full() {
    const img = root?.querySelectorAll("img")[focus];
    if (!img?.naturalWidth) return 1;
    const fit = Math.min(img.clientWidth / img.naturalWidth, img.clientHeight / img.naturalHeight);
    return Math.max(1, 1 / (fit * devicePixelRatio));
  }
  const toggle = () => set(view.zoom > 1 ? 1 : full(), view.x, view.y);

  function drag(event: PointerEvent) {
    if (!(event.buttons & 1) || view.zoom <= 1) return;
    const pane = event.currentTarget as HTMLElement;
    set(view.zoom, view.x + (100 * event.movementX) / (pane.clientWidth * view.zoom),
      view.y + (100 * event.movementY) / (pane.clientHeight * view.zoom));
  }

  function wheel(event: WheelEvent) {
    event.preventDefault();
    set(Math.max(1, Math.min(full(), view.zoom * (event.deltaY < 0 ? 1.25 : 0.8))), view.x, view.y);
  }

  // Arrow right moves the window right, so the image moves left.
  const PAN: Record<string, [number, number]> = {
    ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1],
  };

  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.ctrlKey || event.altKey || event.metaKey) return;
    const pan = event.shiftKey ? PAN[event.code] : undefined;
    if (pan) set(view.zoom, view.x + (pan[0] * STEP) / view.zoom, view.y + (pan[1] * STEP) / view.zoom);
    else if (event.code === "ArrowLeft") onfocus(Math.max(0, focus - 1));
    else if (event.code === "ArrowRight") onfocus(Math.min(items.length - 1, focus + 1));
    else if (event.code === "KeyZ") toggle();
    else if (event.code === "Escape") onclose();
    else return;
    event.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class="compare" data-compare role="region" aria-label={tTool("library.compare.survey", "label")} tabindex="0"
  bind:this={root} {onkeydown}>
  <div class="bar">
    <button type="button" data-help-key="library.view.grid" use:help={"library.view.grid"} onclick={onclose}>
      {tTool("library.view.grid", "label")}
    </button>
    <button type="button" aria-pressed={view.zoom > 1} data-help-key="view.zoom.fit" use:help={"view.zoom.fit"}
      onclick={toggle}>{tTool("view.zoom.fit", "label")}</button>
  </div>
  <div class="panes">
    {#each items as item, i (item.imageId)}
      <button type="button" class="pane" data-pane aria-pressed={i === focus} aria-label={item.filename}
        data-help-key="library.compare.survey" use:help={"library.compare.survey"}
        onclick={() => onfocus(i)} ondblclick={toggle} onpointermove={drag} onwheel={wheel}>
        <img src="{convertFileSrc('preview', 'literaw')}/{item.imageId}/{EDGE}" alt={item.filename} draggable="false"
          style:transform="scale({view.zoom}) translate({view.x}%, {view.y}%)" />
        <Badges {item} />
      </button>
    {/each}
  </div>
</div>

<style>
  .compare {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-canvas-dark);
  }
  .bar {
    display: flex;
    gap: 0.5rem;
    padding: 0.25rem 0.5rem;
    background: var(--bg-panel);
  }
  .bar button {
    min-height: 24px;
  }
  .panes {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    gap: 4px;
    flex: 1;
    min-height: 0;
  }
  .pane {
    position: relative;
    overflow: hidden;
    padding: 0;
    border: 2px solid transparent;
    background: none;
    touch-action: none;
  }
  .pane[aria-pressed="true"] {
    border-color: var(--accent, Highlight);
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
</style>
