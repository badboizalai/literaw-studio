<script lang="ts">
  import { on } from "svelte/events";
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
  import type { CompareState } from "./compareStore.svelte";

  let { compare }: { compare: CompareState } = $props();

  let bar = $state<HTMLDivElement>();
  const percent = $derived(Math.round(compare.divider * 100));
  const move = (to: number) => (compare.divider = Math.min(Math.max(to, 0), 1));

  // `on` gắn thẳng vào phần tử: chặn được trước listener pan của vùng canvas (handler ủy quyền thì không).
  $effect(() => {
    const el = bar!;
    let dragging = false;
    const offs = [
      on(el, "pointerdown", (e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        e.stopPropagation();
        dragging = true;
        el.setPointerCapture?.(e.pointerId);
        el.focus();
      }),
      on(el, "pointermove", (e) => {
        if (!dragging) return;
        const box = el.parentElement!.getBoundingClientRect();
        move(
          compare.orientation === "vertical" ? (e.clientX - box.left) / box.width : (e.clientY - box.top) / box.height,
        );
      }),
      on(el, "pointerup", () => (dragging = false)),
      on(el, "pointercancel", () => (dragging = false)),
      on(el, "keydown", (e) => {
        const sign = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key];
        if (!sign || e.ctrlKey || e.altKey || e.metaKey) return;
        e.preventDefault();
        move((percent + sign * (e.shiftKey ? 10 : 1)) / 100);
      }),
    ];
    return () => offs.forEach((off) => off());
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (separator focus được, REQ-U04-10/-21) -->
<div
  bind:this={bar}
  role="separator"
  tabindex="0"
  class={compare.orientation}
  style:--pos="{compare.divider * 100}%"
  aria-orientation={compare.orientation}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={percent}
  aria-label={tTool("view.compare.divider", "label")}
  use:help={"view.compare.divider"}
></div>

<style>
  div {
    position: absolute;
    touch-action: none;
    background: var(--text-primary);
    background-clip: content-box;
  }
  .vertical {
    top: 0;
    bottom: 0;
    left: var(--pos);
    width: 1px;
    padding: 0 var(--sp-2);
    transform: translateX(-50%);
    cursor: col-resize;
  }
  .horizontal {
    left: 0;
    right: 0;
    top: var(--pos);
    height: 1px;
    padding: var(--sp-2) 0;
    transform: translateY(-50%);
    cursor: row-resize;
  }
</style>
