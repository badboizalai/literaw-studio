<script lang="ts">
  import type { Component, Snippet } from "svelte";
  import { help } from "../help/help.action";
  import { tTool } from "../i18n";
  import type { ModuleId, PanelRegistry, Region, UiLevel } from "./registry/panels";

  const MIN_WIDTH = 240;
  const MAX_WIDTH = 480;
  const STEP = 16;

  let {
    side,
    label,
    collapsed,
    width,
    ontoggle,
    onresize,
    registry,
    module = "library",
    level = "basic",
    panelProps,
    top,
    bottom,
  }: {
    side: Region;
    label: string;
    collapsed: boolean;
    width: number;
    ontoggle: () => void;
    onresize: (width: number) => void;
    registry?: PanelRegistry;
    module?: ModuleId;
    level?: UiLevel;
    panelProps?: Record<string, unknown>;
    top?: Snippet;
    bottom?: Snippet;
  } = $props();

  const visible = $derived(registry?.visible(module, level, side) ?? []);
  const grow = $derived(side === "left" ? 1 : -1);
  const clamp = (value: number) => Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, value));
  let drag = $state<{ pointerId: number; x: number; start: number; width: number }>();
  const savedWidth = $derived(clamp(width));
  const currentWidth = $derived(drag?.width ?? savedWidth);

  $effect(() => {
    if (collapsed) drag = undefined;
  });

  function onkeydown(event: KeyboardEvent) {
    const direction = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (!direction) return;
    event.preventDefault();
    const next = clamp(savedWidth + direction * grow * STEP);
    if (next !== savedWidth) onresize(next);
  }

  function onpointerdown(event: PointerEvent & { currentTarget: HTMLDivElement }) {
    if (event.button !== 0 || drag) return;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    drag = { pointerId: event.pointerId, x: event.clientX, start: currentWidth, width: currentWidth };
  }

  function onpointermove(event: PointerEvent) {
    if (!drag || drag.pointerId !== event.pointerId) return;
    drag.width = clamp(Math.round(drag.start + (event.clientX - drag.x) * grow));
  }

  function onpointerup(event: PointerEvent) {
    if (!drag || drag.pointerId !== event.pointerId) return;
    onpointermove(event);
    const next = drag.width;
    drag = undefined;
    if (next !== savedWidth) onresize(next);
  }

  function cancelDrag(event: PointerEvent) {
    if (drag?.pointerId === event.pointerId) drag = undefined;
  }

  async function loadPanel(load: () => Promise<unknown>) {
    const { default: Panel } = (await load()) as { default: Component };
    return Panel;
  }
</script>

<aside data-region={side} tabindex="-1" aria-label={label} class={side}
  style:width={collapsed ? "2rem" : `${currentWidth}px`}>
  <button type="button" aria-expanded={!collapsed} aria-controls={`side-panel-${side}`}
    aria-label={tTool("view.panel.toggle", "label")}
    data-help-key="view.panel.toggle" use:help={"view.panel.toggle"} onclick={ontoggle}>
    <span aria-hidden="true">{collapsed === (side === "left") ? "›" : "‹"}</span>
  </button>
  <div class="body" id={`side-panel-${side}`} hidden={collapsed}>
    {@render top?.()}
    {#each visible as panel (panel.id)}
      <div data-panel={panel.id}>
        {#await loadPanel(panel.component) then Panel}
          <Panel {...panelProps} {level} />
        {/await}
      </div>
    {/each}
    {@render bottom?.()}
  </div>
  {#if !collapsed}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (A movable separator is focusable and supports arrow keys.) -->
    <div
      class="splitter"
      role="separator"
      aria-orientation="vertical"
      aria-label={tTool("view.panel.resize", "label")}
      aria-controls={`side-panel-${side}`}
      aria-valuemin={MIN_WIDTH}
      aria-valuemax={MAX_WIDTH}
      aria-valuenow={currentWidth}
      tabindex="0"
      data-help-key="view.panel.resize"
      use:help={"view.panel.resize"}
      {onkeydown}
      {onpointerdown}
      {onpointermove}
      {onpointerup}
      onpointercancel={cancelDrag}
      onlostpointercapture={cancelDrag}
    ></div>
  {/if}
</aside>

<style>
  aside {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    max-width: 100%;
    min-height: 0;
    position: relative;
    background: var(--bg-panel);
  }
  aside:focus {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding-inline: 8px;
  }
  button {
    align-self: center;
    min-width: 24px;
    min-height: 24px;
  }
  .splitter {
    position: absolute;
    inset-block: 0;
    width: 8px;
    cursor: col-resize;
    touch-action: none;
    user-select: none;
  }
  .left .splitter { right: 0; }
  .right .splitter { left: 0; }
  .splitter:focus-visible,
  .splitter:hover {
    background: var(--accent);
  }
</style>
