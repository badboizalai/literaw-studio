<!-- CMP-04: point curve per channel, parametric regions and Fade (control-mapping.md §5). -->
<script lang="ts">
  import { tick } from "svelte";
  import { help, helpController } from "../../help/help.action";
  import { locale, tTool } from "../../i18n";
  import type { MessageKey } from "../../i18n/keys.gen";
  import { commands, type Curve_Deserialize } from "../../ipc/bindings";
  import { throttleLatest, unwrap } from "../../ipc/client";
  import type { HistogramData } from "../histogram/decode";
  import type { ParamCommitter } from "../params/commit";
  import type { DevelopParamStore } from "../params/paramStore.svelte";
  import { controlFactory, type ControlDescriptor, type FactoryMeta } from "./ControlFactory";
  import {
    addPoint,
    halfway,
    histogramPath,
    IDENTITY,
    isEnd,
    isOutside,
    linePath,
    MAX_POINTS,
    movePoint,
    moveSplit,
    removePoint,
    samePoints,
    SPLIT_RANGES,
    SPLIT_STEP,
    UNIT,
    type Point,
  } from "./curve/geometry";
  import { curveKey } from "./curve/keyboard";
  import Slider from "./Slider.svelte";
  import Toggle from "./Toggle.svelte";

  interface Props {
    /** Catalog leaves the panel shows; a parametric or Fade leaf that is left out has no control. */
    catalog: readonly FactoryMeta[];
    store: Pick<DevelopParamStore, "get">;
    committer: Pick<ParamCommitter, "begin" | "push" | "end">;
    histogram?: HistogramData | null;
    disabled?: boolean;
    disabledReasonKey?: MessageKey;
  }
  let { catalog, store, committer, histogram = null, disabled = false, disabledReasonKey }: Props = $props();

  /** Key presses closer than this are one History step (REQ-U03-07). */
  const BURST_MS = 600;
  const CHANNELS = [
    { id: "rgb", key: "edit.curve.channel_rgb", bins: "l" },
    { id: "r", key: "edit.curve.channel_r", bins: "r" },
    { id: "g", key: "edit.curve.channel_g", bins: "g" },
    { id: "b", key: "edit.curve.channel_b", bins: "b" },
  ] as const;
  const REGIONS = ["highlights", "lights", "darks", "shadows"];
  const SPLITS = "/curve/parametric/splits";
  const FADE = "/curve/lift_blacks";
  /** State of this editor, not a parameter; only Toggle wants it as a descriptor. */
  const LOCK: ControlDescriptor = {
    kind: "toggle",
    path: "",
    toolKey: "edit.curve.monotone_lock",
    minLevel: "advanced",
    scale: "linear",
    default: true,
    neutral: true,
    bipolar: false,
  };
  const uid = $props.id();

  let channel = $state<(typeof CHANNELS)[number]["id"]>("rgb");
  let lock = $state(true);
  let selected = $state(0);
  let full = $state(false);
  let line = $state.raw<(number | null)[]>([]);
  let drag = $state.raw<{ id: string; move: (e: PointerEvent) => void }>();
  let burst: { path: string; id: string; timer: ReturnType<typeof setTimeout> } | undefined;
  /** Point under the last two presses, -1 for the background: together they are a double-click. */
  let presses = [-1, -1];
  let graph: HTMLElement;
  let strip = $state<HTMLElement>();

  const path = $derived(`/curve/${channel}`);
  const points = $derived.by(() => {
    const stored = store.get(path) as Point[] | undefined;
    return stored?.length ? stored : IDENTITY;
  });
  /** An undo can leave fewer points than the selected index. */
  const active = $derived(Math.min(selected, points.length - 1));
  const splits = $derived(store.get(SPLITS) as number[]);
  const hasSplits = $derived(catalog.some((m) => m.path === SPLITS));
  const bins = $derived(histogram?.[CHANNELS.find((c) => c.id === channel)!.bins]);
  const describe = (paths: string[]) =>
    paths.flatMap((p) => catalog.filter((m) => m.path === p)).map((m) => controlFactory.describe(m));
  const regions = $derived(describe(REGIONS.map((r) => `/curve/parametric/${r}`)));
  const fade = $derived(describe([FADE]));

  const valueText = (i: number) => {
    const [x, y] = points[i].map((v) => Math.round(v * 255));
    return tTool("edit.curve.point_valuetext", "label", { i: i + 1, x, y });
  };
  const percent = (v: number) => new Intl.NumberFormat(locale.current, { style: "percent" }).format(v);

  // --- Drawing. An R, G or B curve is asked for alone, so that its points lie on the line.
  const curve = $derived<Curve_Deserialize>(
    channel === "rgb"
      ? {
          rgb: points,
          parametric: Object.fromEntries([...REGIONS, "splits"].map((k) => [k, store.get(`/curve/parametric/${k}`)])),
          lift_blacks: store.get(FADE) as number,
        }
      : { [channel]: points },
  );
  let asked = 0;
  let answered = 0;
  const sample = throttleLatest(async (c: typeof channel, request: Curve_Deserialize) => {
    const id = ++asked;
    // On an error the old line stays; `dev_set_params` reports the same bad curve.
    const r = await unwrap(commands.curveSample(request)).catch(() => null);
    if (!r || id < answered) return;
    answered = id;
    line = r[c];
  });
  $effect(() => sample(channel, curve));

  // --- Patches.
  function endBurst() {
    if (!burst) return;
    clearTimeout(burst.timer);
    void committer.end(burst.id);
    burst = undefined;
  }
  $effect(() => endBurst);

  function nudge(p: string, push: (id: string) => void) {
    if (burst?.path !== p) endBurst();
    const id = burst?.id ?? committer.begin(p);
    clearTimeout(burst?.timer);
    burst = { path: p, id, timer: setTimeout(endBurst, BURST_MS) };
    push(id);
  }

  /** The diagonal is stored as the default, so that the core can skip the node. */
  function setPoints(next: Point[], id?: string) {
    if (samePoints(next, points)) return;
    full = false;
    committer.push(path, samePoints(next, IDENTITY) ? null : next, id);
  }

  function setSplits(next: number[], id: string) {
    if (next.some((v, i) => v !== splits[i])) committer.push(SPLITS, next, id);
  }

  async function focusPoint(i: number) {
    selected = i;
    await tick();
    graph.querySelectorAll<HTMLElement>("[data-point]")[i]?.focus();
  }

  function add(at: Point, id?: string) {
    full = points.length >= MAX_POINTS;
    const added = addPoint(points, at, lock);
    if (!added) return;
    setPoints(added.points, id);
    return added;
  }

  function insert() {
    if (disabled) return;
    endBurst();
    const added = add(halfway(points, active));
    if (added) void focusPoint(added.index);
  }

  function resetChannel() {
    if (disabled) return;
    endBurst();
    setPoints(IDENTITY);
    full = false;
  }

  function resetSplits() {
    if (disabled) return;
    endBurst();
    committer.push(SPLITS, null);
  }

  // --- Keys.
  function onPointKey(e: KeyboardEvent, i: number) {
    if (disabled || e.ctrlKey || e.metaKey || e.altKey) return;
    const key = curveKey(e.key, e.shiftKey);
    if (!key) return;
    e.preventDefault();
    e.stopPropagation();
    if (key === "insert") insert();
    else if (key === "remove") {
      endBurst();
      setPoints(removePoint(points, i));
    } else {
      const [x, y] = points[i];
      nudge(path, (id) => setPoints(movePoint(points, i, [x + key.dx * UNIT, y + key.dy * UNIT], lock), id));
    }
  }

  function onSplitKey(e: KeyboardEvent, i: number) {
    if (disabled || e.ctrlKey || e.metaKey || e.altKey) return;
    const key = curveKey(e.key, e.shiftKey);
    if (!key || key === "insert") return;
    e.preventDefault();
    e.stopPropagation();
    if (key === "remove") resetSplits();
    else nudge(SPLITS, (id) => setSplits(moveSplit(splits, i, splits[i] + (key.dx + key.dy) * SPLIT_STEP), id));
  }

  // --- Pointer.
  function startDrag(e: PointerEvent, id: string, move: (e: PointerEvent) => void) {
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    helpController.setDragging(true);
    drag = { id, move };
  }

  function stop() {
    if (!drag) return;
    const { id } = drag;
    drag = undefined;
    helpController.setDragging(false);
    void committer.end(id);
  }

  function position(e: PointerEvent): Point {
    const r = graph.getBoundingClientRect();
    return [(e.clientX - r.left) / r.width, 1 - (e.clientY - r.top) / r.height];
  }

  function startPoint(e: PointerEvent) {
    if (disabled || e.button !== 0) return;
    endBurst();
    const at = position(e);
    const id = committer.begin(path);
    const hit = (e.target as Element).closest<HTMLElement>("[data-point]");
    const i = hit ? Number(hit.dataset.point) : add(at, id)?.index;
    presses = [presses[1], hit ? i! : -1];
    if (i === undefined) return;
    void focusPoint(i);
    // Every move starts from here, so a point that comes back into the frame is there again.
    const base = points;
    const grab = hit ? [base[i][0] - at[0], base[i][1] - at[1]] : [0, 0];
    startDrag(e, id, (m) => {
      const to = position(m);
      const next =
        isOutside(to) && !isEnd(base, i)
          ? removePoint(base, i)
          : movePoint(base, i, [to[0] + grab[0], to[1] + grab[1]], lock);
      setPoints(next, id);
    });
  }

  /** The first click on the background adds a point there, so the second one always hits a point. */
  function ondblclick() {
    if (disabled) return;
    if (presses[0] < 0) resetChannel();
    else setPoints(removePoint(points, presses[0]));
  }

  function startSplit(e: PointerEvent, i: number) {
    if (disabled || e.button !== 0) return;
    endBurst();
    (e.currentTarget as HTMLElement).focus();
    const id = committer.begin(SPLITS);
    startDrag(e, id, (m) => {
      const r = strip!.getBoundingClientRect();
      setSplits(moveSplit(splits, i, (m.clientX - r.left) / r.width), id);
    });
  }
</script>

<div class="editor" class:dragging={drag} class:disabled>
  <div class="channels" role="radiogroup" aria-label={tTool("edit.curve.channel", "label")}>
    {#each CHANNELS as c (c.id)}
      <label use:help={c.key}>
        <input
          type="radio"
          name={uid}
          value={c.id}
          data-help-key={c.key}
          bind:group={channel}
          onchange={() => {
            endBurst();
            selected = 0;
            full = false;
          }}
        />
        {tTool(c.key, "label")}
      </label>
    {/each}
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions (pointer surface; the points and buttons have the keys) -->
  <div
    bind:this={graph}
    class="graph"
    data-graph
    data-channel={channel}
    role="group"
    aria-label={tTool("edit.curve.point", "label")}
    use:help={{ key: "edit.curve.point", disabledReasonKey }}
    onmousedown={(e) => e.preventDefault()}
    onpointerdown={startPoint}
    onpointermove={(e) => drag?.move(e)}
    onpointerup={stop}
    onpointercancel={stop}
    onlostpointercapture={stop}
    {ondblclick}
  >
    <svg viewBox="0 0 256 256" preserveAspectRatio="none" aria-hidden="true">
      {#if bins}<path class="bins" data-bins d={histogramPath(bins)} />{/if}
      <path class="grid" d="M64 0V256M128 0V256M192 0V256M0 64H256M0 128H256M0 192H256M0 256L256 0" />
      <path class="line" data-line d={linePath(line)} />
    </svg>
    {#each points as [x, y], i (i)}
      <div
        class="point"
        class:active={i === active}
        data-point={i}
        data-help-key="edit.curve.point"
        role="slider"
        tabindex="0"
        aria-label={tTool("edit.curve.point", "label")}
        aria-valuemin={0}
        aria-valuemax={255}
        aria-valuenow={Math.round(y * 255)}
        aria-valuetext={valueText(i)}
        aria-disabled={disabled}
        style:left="{x * 100}%"
        style:bottom="{y * 100}%"
        onfocus={() => (selected = i)}
        onkeydown={(e) => onPointKey(e, i)}
      ></div>
    {/each}
  </div>
  <div class="axis" aria-hidden="true">
    <span>{0}</span>
    <span class="readout">{valueText(active)}</span>
    <span>{255}</span>
  </div>
  <p class="notice" aria-live="polite">{full ? tTool("edit.curve.max_points", "label") : ""}</p>

  <div class="actions">
    <button type="button" aria-disabled={disabled} use:help={"edit.curve.add_point"} onclick={insert}>
      {tTool("edit.curve.add_point", "label")}
    </button>
    <button type="button" aria-disabled={disabled} use:help={"edit.curve.reset_channel"} onclick={resetChannel}>
      {tTool("edit.curve.reset_channel", "label")}
    </button>
  </div>
  <!-- Toggle and Slider attach `use:help` themselves from `d.toolKey`. -->
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Toggle d={LOCK} value={lock} committer={{ push: (_, v) => (lock = (v ?? true) as boolean) }} {disabled} />

  {#if hasSplits}
    <div bind:this={strip} class="splits" data-splits>
      {#each splits as split, i (i)}
        <div
          class="split"
          role="slider"
          tabindex="0"
          use:help={{ key: "edit.curve.param_splits", disabledReasonKey }}
          aria-label="{tTool('edit.curve.param_splits', 'label')} {i + 1}"
          aria-valuemin={SPLIT_RANGES[i][0] * 100}
          aria-valuemax={SPLIT_RANGES[i][1] * 100}
          aria-valuenow={Math.round(split * 100)}
          aria-valuetext={percent(split)}
          aria-disabled={disabled}
          style:left="{split * 100}%"
          onkeydown={(e) => onSplitKey(e, i)}
          onpointerdown={(e) => startSplit(e, i)}
          onpointermove={(e) => drag?.move(e)}
          onpointerup={stop}
          onpointercancel={stop}
          onlostpointercapture={stop}
          ondblclick={resetSplits}
        ></div>
      {/each}
    </div>
  {/if}
  {#each [...regions, ...fade] as d (d.path)}
    <!-- eslint-disable-next-line literaw/require-help-key -->
    <Slider {d} value={store.get(d.path) as number} {committer} {disabled} {disabledReasonKey} />
  {/each}
</div>

<style>
  .editor {
    display: grid;
    gap: var(--sp-1);
    user-select: none;
  }
  .disabled {
    color: var(--text-disabled);
  }
  .channels,
  .axis,
  .actions {
    display: flex;
    justify-content: space-between;
  }
  .graph {
    position: relative;
    aspect-ratio: 1;
    margin: 0 6px;
    border: 1px solid var(--border);
    background: var(--bg-app);
    touch-action: none;
    --curve: var(--text-primary);
  }
  .graph[data-channel="r"] {
    --curve: #ff3b30;
  }
  .graph[data-channel="g"] {
    --curve: #34c759;
  }
  .graph[data-channel="b"] {
    --curve: #2f7bff;
  }
  svg {
    position: absolute;
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  path {
    fill: none;
    vector-effect: non-scaling-stroke;
  }
  .bins {
    fill: var(--text-secondary);
    opacity: 0.3;
  }
  .grid {
    stroke: var(--border);
  }
  .line {
    stroke: var(--curve);
    stroke-width: 1.5;
  }
  .point,
  .split {
    position: absolute;
    width: 12px;
    height: 12px;
    border: 2px solid var(--text-primary);
    background: var(--bg-app);
  }
  .point {
    border-radius: 50%;
    transform: translate(-50%, 50%);
  }
  .point.active {
    background: var(--curve);
  }
  .disabled .line,
  .disabled .point,
  .disabled .split {
    opacity: 0.5;
  }
  .axis {
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
  }
  .dragging .readout {
    font-size: var(--fs-xl);
  }
  .notice {
    margin: 0;
    color: var(--warning);
    font-size: var(--fs-xs);
  }
  .splits {
    position: relative;
    height: 16px;
    margin: 0 6px;
    background: linear-gradient(var(--border), var(--border)) center / 100% 4px no-repeat;
  }
  .split {
    top: 50%;
    cursor: ew-resize;
    touch-action: none;
    transform: translate(-50%, -50%) rotate(45deg);
  }
</style>
