<!-- Target and source handles over the canvas: DOM buttons, so they are focusable and named. -->
<script lang="ts">
  import { cssToImage, imageToCss, type ViewTransform } from "../../../canvas/transform";
  import { help } from "../../../help/help.action";
  import { t } from "../../../i18n";
  import type { HealController, HealItem, Point } from "./heal.svelte";

  let { heal, view, long, onleave }: {
    heal: HealController;
    view: ViewTransform;
    /** Long edge of the source: the unit of the radius. */
    long: number;
    onleave: () => void;
  } = $props();

  type Which = "target" | "source";
  let root = $state<HTMLDivElement>();
  let drag: { id: number; gesture: string } | undefined;
  let gestures = 0;

  export function focusFirst(): boolean {
    const first = root?.querySelector("button");
    first?.focus();
    return !!first;
  }

  const css = (p: Point) => imageToCss(view, ...p);
  const key = (which: Which) => (which === "target" ? "viewPt" : "sourceViewPt");
  const name = (which: Which, p: Point) =>
    t(`common.retouch.heal_${which}`, {
      x: Math.round((p[0] / view.imageW) * 100),
      y: Math.round((p[1] / view.imageH) * 100),
    });

  function move(op: HealItem, which: Which, to: Point, gesture: string) {
    // Kept until the core answers, so that repeated arrow keys add up.
    heal.ops = heal.ops.map((o) => (o.id === op.id ? { ...o, [which]: to } : o));
    heal.update(op.id, { [key(which)]: to }, gesture);
  }

  function onkeydown(e: KeyboardEvent, op: HealItem, which: Which) {
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.code];
    const p = op[which];
    if (d && p) {
      const step = Math.max(1, (op.r * long) / 2) * (e.shiftKey ? 5 : 1);
      move(op, which, [p[0] + d[0] * step, p[1] + d[1] * step], `key-${which}-${gestures}`);
    } else if (e.code === "Delete" || e.code === "Backspace") {
      heal.remove(op.id);
      onleave();
    } else if (e.code === "Escape") onleave();
    else {
      if (e.code === "Tab") e.stopPropagation(); // native focus order, not the panel toggle
      return;
    }
    e.preventDefault();
    e.stopPropagation();
  }

  function onpointerdown(e: PointerEvent & { currentTarget: HTMLButtonElement }, op: HealItem) {
    if (e.button !== 0) return;
    e.currentTarget.focus();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    heal.selected = op.id;
    drag = { id: e.pointerId, gesture: `drag-${++gestures}` };
  }

  function onpointermove(e: PointerEvent, op: HealItem, which: Which) {
    if (drag?.id !== e.pointerId || !root) return;
    const box = root.getBoundingClientRect();
    move(op, which, cssToImage(view, e.clientX - box.left, e.clientY - box.top), drag.gesture);
  }
</script>

{#snippet handle(op: HealItem, which: Which, p: Point)}
  {@const [x, y] = css(p)}
  <button type="button" class={which} data-handle={which} data-help-key="retouch.heal.{which === "source" ? "sample_source" : op.mode === "heal" ? "spot" : op.mode}"
    use:help={which === "source" ? "retouch.heal.sample_source" : op.mode === "heal" ? "retouch.heal.spot" : `retouch.heal.${op.mode}`}
    aria-label={name(which, p)} aria-pressed={heal.selected === op.id}
    style:left="{x}px" style:top="{y}px"
    onfocus={() => { heal.selected = op.id; gestures++; }}
    onkeydown={(e) => onkeydown(e, op, which)}
    onpointerdown={(e) => onpointerdown(e, op)}
    onpointermove={(e) => onpointermove(e, op, which)}
    onpointerup={() => (drag = undefined)}
    onpointercancel={() => (drag = undefined)}></button>
{/snippet}

<div class="handles" bind:this={root}>
  <svg aria-hidden="true">
    {#each heal.ops as op (op.id)}
      {#if op.id === heal.selected && op.target && op.source}
        {@const [x1, y1] = css(op.target)}
        {@const [x2, y2] = css(op.source)}
        <line {x1} {y1} {x2} {y2} stroke="black" stroke-width="3" />
        <line {x1} {y1} {x2} {y2} stroke="white" stroke-width="1" />
      {/if}
    {/each}
  </svg>
  {#each heal.ops as op (op.id)}
    {#if op.target}{@render handle(op, "target", op.target)}{/if}
    {#if op.source && op.id === heal.selected}{@render handle(op, "source", op.source)}{/if}
  {/each}
</div>

<style>
  .handles,
  svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    pointer-events: none;
  }
  button {
    position: absolute;
    width: 16px;
    height: 16px;
    padding: 0;
    transform: translate(-50%, -50%);
    background: transparent;
    border: 2px solid white;
    border-radius: 50%;
    box-shadow: 0 0 0 1px black;
    pointer-events: auto;
    touch-action: none;
    cursor: move;
  }
  button.source {
    border-style: dashed;
  }
  button[aria-pressed="true"] {
    background: color-mix(in srgb, var(--accent) 60%, transparent);
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
