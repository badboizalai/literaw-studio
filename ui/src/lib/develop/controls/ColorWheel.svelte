<!-- CMP-05: one {h,s,l} wheel (control-mapping.md §5). Blending and Balance are plain catalog sliders. -->
<script lang="ts">
  import { help, helpController } from "../../help/help.action";
  import { locale, tTool } from "../../i18n";
  import type { MessageKey, ToolKey } from "../../i18n/keys.gen";
  import type { ParamCommitter } from "../params/commit";
  import type { ControlDescriptor } from "./ControlFactory";
  import NumericField from "./NumericField.svelte";
  import { formatNumeric } from "./numeric";
  import Slider from "./Slider.svelte";
  import { keyStep, type Wheel } from "./wheel/keyboard";
  import { fromPolar, toPolar } from "./wheel/polar";

  interface Props {
    /** The group descriptor from `describeWheel`. */
    d: ControlDescriptor;
    /** Its three leaves, for ranges and steps. */
    axes: Record<keyof Wheel, ControlDescriptor>;
    value: Wheel;
    committer: Pick<ParamCommitter, "begin" | "push" | "end">;
    disabled?: boolean;
    disabledReasonKey?: MessageKey;
  }
  let { d, axes, value, committer, disabled = false, disabledReasonKey }: Props = $props();

  /** Key presses closer than this are one History step (REQ-U03-07). */
  const BURST_MS = 600;
  /** Radius (in radii) where a press does not move the dot, so a double-click there is only a reset. */
  const CENTRE = 0.1;
  const AXIS_KEYS: Record<keyof Wheel, ToolKey> = {
    h: "edit.grading.axis_hue",
    s: "edit.grading.axis_saturation",
    l: "edit.grading.axis_luminance",
  };

  const toolKey = $derived(d.toolKey!);
  const label = $derived(tTool(toolKey, "label"));
  const named = (a: keyof Wheel): ControlDescriptor => ({ ...axes[a], toolKey: AXIS_KEYS[a] });
  const lum = $derived({ ...named("l"), path: `${d.path}/l`, bipolar: true });
  const text = (a: keyof Wheel) => formatNumeric(value[a], axes[a], locale.current);
  const dot = $derived(fromPolar(value.h, value.s));

  let wheel: HTMLElement;
  let drag: string | undefined = $state.raw();
  let burst: { id: string; timer: ReturnType<typeof setTimeout> } | undefined;

  function endBurst() {
    if (!burst) return;
    clearTimeout(burst.timer);
    void committer.end(burst.id);
    burst = undefined;
  }
  $effect(() => endBurst);

  function reset() {
    if (disabled) return;
    endBurst();
    committer.push(d.path, null);
  }

  function onkeydown(e: KeyboardEvent) {
    if (disabled || e.ctrlKey || e.metaKey) return;
    if (e.key === "Delete" || e.key === "Backspace") reset();
    else {
      const patch = keyStep(value, e.key, e.shiftKey, e.altKey);
      if (!patch) return;
      const id = burst?.id ?? committer.begin(d.path);
      clearTimeout(burst?.timer);
      burst = { id, timer: setTimeout(endBurst, BURST_MS) };
      committer.push(d.path, patch, id);
    }
    e.preventDefault();
    e.stopPropagation();
  }

  /** Pointer offset from the centre, in radii. */
  function offset(e: MouseEvent) {
    const r = wheel.getBoundingClientRect();
    const x = (e.clientX - r.left) / (r.width / 2) - 1;
    const y = (e.clientY - r.top) / (r.height / 2) - 1;
    return { x, y, radius: Math.hypot(x, y) };
  }

  function set(e: PointerEvent, id: string) {
    const { x, y } = offset(e);
    const { h, s } = toPolar(x, y);
    committer.push(d.path, { h: e.shiftKey ? value.h : h, s }, id);
  }

  function start(e: PointerEvent) {
    // The sliders' tooltips are mounted inside the wheel: a press there is not a drag.
    if (disabled || e.button !== 0 || (e.target as Element).closest("[role=tooltip]")) return;
    endBurst();
    wheel.setPointerCapture?.(e.pointerId);
    wheel.querySelector<HTMLElement>("[role=slider]")!.focus();
    helpController.setDragging(true);
    drag = committer.begin(d.path);
    // A press on the dot or the centre waits for a move.
    if (!(e.target as Element).closest("[data-dot]") && offset(e).radius > CENTRE) set(e, drag);
  }

  function move(e: PointerEvent) {
    if (drag) set(e, drag);
  }

  function stop() {
    if (!drag) return;
    const id = drag;
    drag = undefined;
    helpController.setDragging(false);
    void committer.end(id);
  }
</script>

<div class="group" class:dragging={drag} class:disabled role="group" aria-label={label}>
  <span use:help={{ key: toolKey, disabledReasonKey }}>{label}</span>
  <!-- svelte-ignore a11y_no_static_element_interactions (pointer surface; the sliders inside have the keys) -->
  <div
    bind:this={wheel}
    class="wheel"
    data-wheel
    onpointerdown={start}
    onpointermove={move}
    onpointerup={stop}
    onpointercancel={stop}
    onlostpointercapture={stop}
    ondblclick={(e) => offset(e).radius <= CENTRE && reset()}
  >
    <div
      class="disc"
      role="slider"
      tabindex="0"
      data-help-key={toolKey}
      use:help={{ key: AXIS_KEYS.h, disabledReasonKey }}
      aria-label={tTool(AXIS_KEYS.h, "label")}
      aria-valuemin={axes.h.min}
      aria-valuemax={axes.h.max}
      aria-valuenow={value.h}
      aria-valuetext={text("h")}
      aria-disabled={disabled}
      {onkeydown}
    ></div>
    <div
      class="dot"
      data-dot
      role="slider"
      tabindex="0"
      use:help={{ key: AXIS_KEYS.s, disabledReasonKey }}
      aria-label={tTool(AXIS_KEYS.s, "label")}
      aria-valuemin={axes.s.min}
      aria-valuemax={axes.s.max}
      aria-valuenow={value.s}
      aria-valuetext={text("s")}
      aria-disabled={disabled}
      style:left="{50 + dot.x * 50}%"
      style:top="{50 + dot.y * 50}%"
      {onkeydown}
    ></div>
  </div>
  {#each ["h", "s"] as const as a (a)}
    <div class="row">
      <span>{tTool(AXIS_KEYS[a], "label")}</span>
      <NumericField d={named(a)} value={value[a]} {disabled} oncommit={(v) => committer.push(d.path, { [a]: v })} />
    </div>
  {/each}
  <!-- Slider attaches `use:help` itself from `d.toolKey`. -->
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Slider d={lum} value={value.l} {committer} {disabled} {disabledReasonKey} />
  <button type="button" aria-disabled={disabled} use:help={"edit.grading.wheel_reset"} onclick={reset}>
    {tTool("edit.grading.wheel_reset", "label")}
  </button>
</div>

<style>
  .group {
    display: grid;
    gap: var(--sp-1);
    user-select: none;
  }
  .disabled {
    color: var(--text-disabled);
  }
  .wheel {
    position: relative;
    justify-self: center;
    width: 128px;
    height: 128px;
    touch-action: none;
  }
  /* A static gradient: only the dot is repainted. Conic runs clockwise, so the hues are listed backwards. */
  .disc {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    background:
      radial-gradient(closest-side, #fff, transparent),
      conic-gradient(from 90deg, #f00, #f0f, #00f, #0ff, #0f0, #ff0, #f00);
  }
  .disabled .disc {
    opacity: 0.4;
  }
  .dot {
    position: absolute;
    width: 12px;
    height: 12px;
    border: 2px solid #000;
    border-radius: 50%;
    background: #fff;
    transform: translate(-50%, -50%);
  }
  .row {
    display: grid;
    grid-template-columns: 1fr auto;
  }
  .dragging :global(.value) {
    font-size: var(--fs-xl);
  }
</style>
