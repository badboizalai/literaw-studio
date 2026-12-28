<!-- Virtualized Library grid (SPEC-U02 REQ-U02-10, -29). -->
<script lang="ts">
  import { createVirtualizer } from "@tanstack/svelte-virtual";
  import { onDestroy, untrack } from "svelte";
  import { get } from "svelte/store";
  import { t } from "../i18n";
  import type { ImageSummary_Serialize } from "../ipc/bindings";
  import GridCell from "./GridCell.svelte";
  import { moveTarget } from "./gridKeys";
  import { select, type Mods, type Selection } from "./selection";

  let { total, cellSize, selection, itemAt, onselect, onviewport, oncontext }: {
    total: number;
    cellSize: number;
    selection: Selection;
    itemAt: (index: number) => ImageSummary_Serialize | undefined;
    onselect: (selection: Selection) => void;
    oncontext?: (x: number, y: number) => void;
    onviewport?: (firstIndex: number, lastIndex: number) => void;
  } = $props();

  const uid = $props.id();
  let scroller = $state<HTMLDivElement>();
  let width = $state(0);
  let height = $state(0);
  const cols = $derived(Math.max(1, Math.floor(width / cellSize)));
  const rows = $derived(Math.ceil(total / cols));

  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => scroller ?? null,
    estimateSize: () => cellSize,
    overscan: 2,
  });
  $effect(() => {
    const options = { count: rows, getScrollElement: () => scroller ?? null, estimateSize: () => cellSize };
    untrack(() => {
      get(virtualizer).setOptions(options);
      get(virtualizer).measure();
    });
  });

  // lib_set_viewport feed: at most one report per 100 ms, always ending on the latest range.
  let range: [number, number] | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const visible = $virtualizer.range;
    if (!visible || !total) return;
    const next: [number, number] = [visible.startIndex * cols, Math.min(total, (visible.endIndex + 1) * cols) - 1];
    if (range?.[0] === next[0] && range[1] === next[1]) return;
    range = next;
    timer ??= setTimeout(() => {
      timer = undefined;
      if (range) onviewport?.(...range);
    }, 100);
  });
  onDestroy(() => clearTimeout(timer));

  const idAt = (index: number) => itemAt(index)?.imageId;

  function makePrimary(index: number) {
    const id = idAt(index);
    if (id && selection.ids.has(id)) onselect({ ...selection, primary: id, focus: index });
  }

  function pick(index: number, mods: Mods, alt: boolean) {
    if (alt) makePrimary(index);
    else onselect(select(selection, index, mods, idAt));
    scroller?.focus();
  }

  function context(index: number, x: number, y: number) {
    const id = idAt(index);
    if (!id) return;
    if (selection.ids.has(id)) makePrimary(index);
    else pick(index, {}, false);
    scroller?.focus();
    oncontext?.(x, y);
  }

  function onkeydown(event: KeyboardEvent) {
    if (oncontext && (event.code === "ContextMenu" || (event.shiftKey && event.code === "F10"))) {
      const rect = document.getElementById(`${uid}-${selection.focus}`)?.getBoundingClientRect();
      if (rect) context(selection.focus, rect.left, rect.bottom);
      event.preventDefault();
      return;
    }
    if (event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey && event.code === "Enter") {
      makePrimary(selection.focus);
      event.preventDefault();
      return;
    }
    if (event.altKey || event.metaKey) return;
    const mods = { shift: event.shiftKey, ctrl: event.ctrlKey };
    const target = moveTarget(event.code, selection.focus, cols, Math.max(1, Math.floor(height / cellSize)), total);
    if (target !== null) {
      // Ctrl alone moves the cursor and keeps the selection.
      onselect(mods.ctrl && !mods.shift ? { ...selection, focus: target } : select(selection, target, mods, idAt));
      get(virtualizer).scrollToIndex(Math.floor(target / cols));
    } else if (event.code === "Space") {
      onselect(select(selection, selection.focus, { ctrl: true }, idAt));
    } else return;
    event.preventDefault();
  }
</script>

<div
  class="grid"
  bind:this={scroller}
  bind:clientWidth={width}
  bind:clientHeight={height}
  role="grid"
  tabindex="0"
  aria-label={t("common.library_grid.region")}
  aria-multiselectable="true"
  aria-rowcount={rows}
  aria-colcount={cols}
  aria-activedescendant="{uid}-{selection.focus}"
  {onkeydown}
>
  <div role="presentation" class="spacer" style:height="{$virtualizer.getTotalSize()}px">
    {#each $virtualizer.getVirtualItems() as row (row.index)}
      <div role="row" aria-rowindex={row.index + 1} class="row" style:transform="translateY({row.start}px)">
        {#each { length: Math.min(cols, total - row.index * cols) }, column (column)}
          {@const index = row.index * cols + column}
          {@const item = itemAt(index)}
          <GridCell
            id="{uid}-{index}"
            {item}
            {column}
            size={cellSize}
            selected={!!item && selection.ids.has(item.imageId)}
            primary={!!item && item.imageId === selection.primary}
            focused={index === selection.focus}
            oncontextmenu={oncontext && item ? (event) => {
              event.preventDefault();
              context(index, event.clientX, event.clientY);
            } : undefined}
            onpick={(e) => pick(index, { shift: e.shiftKey, ctrl: e.ctrlKey }, e.altKey)}
          />
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .grid {
    height: 100%;
    overflow: auto;
  }
  .spacer {
    position: relative;
  }
  .row {
    position: absolute;
    top: 0;
    left: 0;
    display: flex;
  }
</style>
