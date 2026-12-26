<!-- CMP-01: interaction matrix of control-mapping.md §3. -->
<script lang="ts">
  import { help, helpController, type HelpOptions } from "../../help/help.action";
  import { locale, tTool } from "../../i18n";
  import type { MessageKey } from "../../i18n/keys.gen";
  import type { ParamCommitter } from "../params/commit";
  import type { ControlDescriptor } from "./ControlFactory";
  import NumericField from "./NumericField.svelte";
  import { formatNumeric } from "./numeric";
  import { makeScale, snap } from "./scales";

  interface Props {
    d: ControlDescriptor;
    value: number;
    committer: Pick<ParamCommitter, "begin" | "push" | "end">;
    disabled?: boolean;
    disabledReasonKey?: MessageKey;
  }
  let { d, value, committer, disabled = false, disabledReasonKey }: Props = $props();

  /** Presses and wheel notches closer than this are one History step (REQ-U03-07). */
  const BURST_MS = 600;
  const STEPS: Record<string, number> = {
    ArrowRight: 1,
    ArrowUp: 1,
    ArrowLeft: -1,
    ArrowDown: -1,
    PageUp: 10,
    PageDown: -10,
  };
  const GRADIENTS: Record<string, string> = {
    "edit.basic.temperature": "temp",
    "edit.basic.tint": "tint",
    "edit.hsl.hue": "hue",
  };

  const toolKey = $derived(d.toolKey!);
  const label = $derived(tTool(toolKey, "label"));
  const scale = $derived(makeScale(d));
  const format = $derived.by(() => {
    const current = locale.current;
    return (v: number) => formatNumeric(v, d, current);
  });
  const options: HelpOptions = $derived({
    key: toolKey,
    disabledReasonKey,
    slider: { defaultValue: d.default as number, format },
  });

  let track: HTMLElement;
  let editing = $state(false);
  let drag: { id: string; scrub: boolean; x: number; at: number } | undefined = $state.raw();
  let burst: { id: string; timer: ReturnType<typeof setTimeout> } | undefined;

  function endBurst() {
    if (!burst) return;
    clearTimeout(burst.timer);
    void committer.end(burst.id);
    burst = undefined;
  }
  $effect(() => endBurst);

  function set(next: number, dragId?: string) {
    if (next !== value) committer.push(d.path, next, dragId);
  }

  function nudge(steps: number) {
    const id = burst?.id ?? committer.begin(d.path);
    clearTimeout(burst?.timer);
    burst = { id, timer: setTimeout(endBurst, BURST_MS) };
    set(snap(value + steps * d.step!, d), id);
  }

  /** `null` = the default of this session's source kind. */
  function reset() {
    if (disabled) return;
    endBurst();
    if (value !== d.default) committer.push(d.path, null);
  }

  function onkeydown(e: KeyboardEvent) {
    if (disabled || e.ctrlKey || e.metaKey) return;
    if (e.key in STEPS) nudge(STEPS[e.key] * (e.shiftKey && e.key.startsWith("Arrow") ? 10 : 1));
    else if (e.key === "Home" || e.key === "End") {
      endBurst();
      set((e.key === "Home" ? d.min : d.max)!);
    } else if (e.key === "Delete" || e.key === "Backspace") reset();
    else if (e.key === "Enter") editing = true;
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  // Without focus or Alt the wheel scrolls the panel (REQ-U03-10).
  function onwheel(e: WheelEvent) {
    const delta = e.deltaY || e.deltaX; // Shift turns a wheel sideways
    if (disabled || !delta || (document.activeElement !== track && !e.altKey)) return;
    e.preventDefault();
    nudge(-Math.sign(delta) * (e.shiftKey ? 10 : 1));
  }

  function start(e: PointerEvent, scrub: boolean) {
    if (disabled || e.button !== 0) return;
    endBurst();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    helpController.setDragging(true);
    let at = scrub ? value : scale.toPos(value);
    const id = committer.begin(d.path);
    if (!scrub) {
      track.focus();
      // A press on the track jumps there; on the thumb it does not, so a double-click stays one reset.
      if (!(e.target as Element).closest("[data-thumb]")) {
        const rect = track.getBoundingClientRect();
        at = (e.clientX - rect.left) / rect.width;
        set(scale.fromPos(at), id);
      }
    }
    drag = { id, scrub, x: e.clientX, at };
  }

  function move(e: PointerEvent) {
    if (!drag || e.clientX === drag.x) return;
    const dx = (e.clientX - drag.x) * (e.shiftKey ? 0.1 : 1);
    drag.x = e.clientX;
    // Scrub: 1 step per 2 px. `at` keeps the fraction a step would lose.
    drag.at += drag.scrub ? (dx / 2) * d.step! : dx / track.getBoundingClientRect().width;
    set(drag.scrub ? snap(drag.at, d) : scale.fromPos(drag.at), drag.id);
  }

  function stop() {
    if (!drag) return;
    const { id } = drag;
    drag = undefined;
    helpController.setDragging(false);
    void committer.end(id);
  }
</script>

<div class="row" class:dragging={drag} class:disabled>
  <!-- svelte-ignore a11y_no_static_element_interactions (pointer shortcut; the slider below has the keys) -->
  <span
    class="label"
    data-label
    onpointerdown={(e) => start(e, true)}
    onpointermove={move}
    onpointerup={stop}
    onpointercancel={stop}
    onlostpointercapture={stop}
    ondblclick={reset}
    >{label}{#if value !== d.default}<span class="dot" data-modified aria-hidden="true">◆</span>{/if}</span
  >
  <NumericField {d} {value} {disabled} bind:editing oncommit={(v) => set(v)} onclose={() => track.focus()} />
  <div
    bind:this={track}
    class="track"
    role="slider"
    tabindex="0"
    aria-label={label}
    aria-valuemin={d.min}
    aria-valuemax={d.max}
    aria-valuenow={value}
    aria-valuetext={format(value)}
    aria-disabled={disabled}
    data-gradient={GRADIENTS[toolKey]}
    data-help-key={toolKey}
    use:help={options}
    {onkeydown}
    {onwheel}
    onpointerdown={(e) => start(e, false)}
    onpointermove={move}
    onpointerup={stop}
    onpointercancel={stop}
    onlostpointercapture={stop}
    ondblclick={reset}
  >
    {#if d.bipolar}<span class="neutral" data-neutral style:left="{scale.toPos(d.neutral as number) * 100}%"></span>{/if}
    <span class="thumb" data-thumb style:left="{scale.toPos(value) * 100}%"></span>
  </div>
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    column-gap: var(--sp-2);
    user-select: none;
  }
  .disabled {
    color: var(--text-disabled);
  }
  .label {
    cursor: ew-resize;
    touch-action: none;
  }
  .dot {
    margin-left: var(--sp-1);
    color: var(--accent);
    font-size: var(--fs-xs);
  }
  .dragging :global(.value) {
    font-size: var(--fs-xl);
  }
  .track {
    position: relative;
    grid-column: 1 / -1;
    height: 16px;
    margin: 0 6px;
    background: linear-gradient(var(--border), var(--border)) center / 100% 4px no-repeat;
    touch-action: none;
  }
  .track[data-gradient] {
    background-size: 100% 6px;
  }
  .track[data-gradient="temp"] {
    background-image: linear-gradient(to right, #3b6fd1, #d9d9d9, #e0b13c);
  }
  .track[data-gradient="tint"] {
    background-image: linear-gradient(to right, #3fa45b, #d9d9d9, #c4479f);
  }
  .track[data-gradient="hue"] {
    background-image: linear-gradient(to right, #d94141, #d9c941, #41b85a, #41b8d9, #4159d9, #c441c4, #d94141);
  }
  .neutral,
  .thumb {
    position: absolute;
    top: 50%;
    transform: translate(-50%, -50%);
  }
  .neutral {
    width: 2px;
    height: 10px;
    background: var(--text-secondary);
  }
  .thumb {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--text-primary);
  }
  .disabled .thumb {
    background: var(--text-disabled);
  }
</style>
