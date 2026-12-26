<script lang="ts">
  import { autoUpdate, computePosition, flip, limitShift, offset, shift, size } from "@floating-ui/dom";

  let { target, panel }: { target: HTMLElement; panel: HTMLElement } = $props();
  let hole = $state({ top: 0, left: 0, right: 0, bottom: 0 });

  $effect(() => {
    const anchor = target;
    const floating = panel;
    let active = true;
    const stop = autoUpdate(anchor, floating, () => {
      const rect = anchor.getBoundingClientRect();
      hole = {
        top: Math.max(0, rect.top),
        left: Math.max(0, rect.left),
        right: Math.max(0, window.innerWidth - rect.right),
        bottom: Math.max(0, window.innerHeight - rect.bottom),
      };
      void computePosition(anchor, floating, {
        strategy: "fixed",
        placement: "left",
        middleware: [
          offset(8),
          flip({ padding: 8, fallbackPlacements: ["right", "bottom", "top"] }),
          shift({ padding: 8, limiter: limitShift() }),
          size({ padding: 8, apply({ availableWidth, availableHeight }) {
            if (!active) return;
            floating.style.setProperty("--tour-width", `${Math.max(0, availableWidth)}px`);
            floating.style.setProperty("--tour-height", `${Math.max(0, availableHeight)}px`);
          } }),
        ],
      }).then(({ x, y }) => {
        if (active) Object.assign(floating.style, { left: `${x}px`, top: `${y}px`, right: "auto", bottom: "auto" });
      });
    });
    return () => {
      active = false;
      stop();
      for (const prop of ["left", "top", "right", "bottom", "--tour-width", "--tour-height"]) floating.style.removeProperty(prop);
    };
  });
</script>

<div
  class="spotlight"
  aria-hidden="true"
  style:--top={`${hole.top}px`}
  style:--left={`${hole.left}px`}
  style:--right={`${hole.right}px`}
  style:--bottom={`${hole.bottom}px`}
>
  <div class="top"></div>
  <div class="left"></div>
  <div class="right"></div>
  <div class="bottom"></div>
  <div class="outline"></div>
</div>

<style>
  .spotlight {
    position: fixed;
    inset: 0;
    z-index: 59;
    pointer-events: none;
  }
  .spotlight > div { position: absolute; background: rgb(0 0 0 / 50%); }
  .top { inset: 0 0 auto; height: var(--top); }
  .bottom { inset: auto 0 0; height: var(--bottom); }
  .left { inset: var(--top) auto var(--bottom) 0; width: var(--left); }
  .right { inset: var(--top) 0 var(--bottom) auto; width: var(--right); }
  .spotlight > .outline {
    inset: var(--top) var(--right) var(--bottom) var(--left);
    background: transparent;
    box-shadow: 0 0 0 2px #fff, 0 0 0 4px #000;
  }
</style>
