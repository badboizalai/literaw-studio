<script lang="ts">
  import { cssToImage, type ViewTransform } from "../../canvas/transform";
  import { beginBrushStroke, strokePoint, type MaskBrushSettings } from "./brush";

  let { sessionId, maskId, cid, settings, orientedSize, view, reportError, begin = beginBrushStroke }: {
    sessionId: string;
    maskId: string;
    cid: string | null;
    settings: MaskBrushSettings;
    orientedSize: [number, number];
    view: ViewTransform;
    reportError: (error: unknown) => void;
    begin?: typeof beginBrushStroke;
  } = $props();

  let cursor = $state<[number, number]>();
  let active: { id: number; stroke: ReturnType<typeof beginBrushStroke> } | undefined;

  // shortcut: ignores crop/perspective scale between O and V; use the geometry Jacobian if the ring visibly drifts.
  const radius = $derived(settings.r * Math.max(...orientedSize) * view.scale);

  function local(event: PointerEvent & { currentTarget: HTMLElement }): [number, number] {
    const rect = event.currentTarget.getBoundingClientRect();
    return [event.clientX - rect.left, event.clientY - rect.top];
  }

  function add(event: PointerEvent, [x, y]: [number, number]) {
    const [u, v] = cssToImage(view, x, y);
    active?.stroke.add(strokePoint(view, u / view.imageW, v / view.imageH, event));
  }

  function end(event: PointerEvent, commit: boolean) {
    if (event.pointerId !== active?.id) return;
    const { stroke } = active;
    active = undefined;
    void (commit ? stroke.finish() : stroke.cancel()).catch(reportError);
  }

  // Leaving the tool mid-gesture must not leave an open stroke in the core.
  $effect(() => () => void active?.stroke.cancel().catch(reportError));
</script>

<!-- Freehand painting is pointer-only; size and feather have keyboard shortcuts. -->
<div
  class="brush-layer"
  role="presentation"
  onpointerdown={(event) => {
    if (active || event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    active = { id: event.pointerId, stroke: begin(sessionId, maskId, cid, settings, event.altKey, reportError) };
    add(event, local(event));
  }}
  onpointermove={(event) => {
    cursor = local(event);
    if (event.pointerId === active?.id) add(event, cursor);
  }}
  onpointerup={(event) => end(event, true)}
  onpointercancel={(event) => end(event, false)}
  onlostpointercapture={(event) => end(event, true)}
  onpointerleave={() => (cursor = undefined)}
>
  {#if cursor}
    <svg aria-hidden="true">
      {#each [radius, radius * (1 - settings.feather)] as r, ring (ring)}
        <circle cx={cursor[0]} cy={cursor[1]} {r} stroke="black" stroke-width="3" />
        <circle cx={cursor[0]} cy={cursor[1]} {r} stroke="white" stroke-width="1" />
      {/each}
    </svg>
  {/if}
</div>

<style>
  .brush-layer {
    position: absolute;
    inset: 0;
    touch-action: none;
    cursor: crosshair;
  }
  svg {
    width: 100%;
    height: 100%;
    fill: none;
    pointer-events: none;
  }
</style>
