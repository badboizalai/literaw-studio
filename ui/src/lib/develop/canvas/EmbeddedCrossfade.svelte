<script lang="ts">
  import type { Snippet } from "svelte";
  import { tTool } from "../../i18n";

  interface Props {
    /** Ảnh nhúng; giữ tới khi khung `final` đầu tiên về. */
    embedded: string | null;
    ready: boolean;
    width?: number;
    height?: number;
    children?: Snippet;
  }
  let { embedded, ready, width, height, children }: Props = $props();

  const FADE_MS = 150;
  const reduced = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
  let showEmbedded = $state(true);
  let fading = $state(false);

  $effect(() => {
    if (!ready) return;
    // reduced motion: chuyển tức thì, không crossfade.
    if (reduced) {
      showEmbedded = false;
      return;
    }
    fading = true;
    const timer = setTimeout(() => (showEmbedded = false), FADE_MS);
    return () => clearTimeout(timer);
  });
</script>

<div class="embedded-crossfade" style:width={width === undefined ? "100%" : `${width}px`} style:height={height === undefined ? "100%" : `${height}px`}>
  {@render children?.()}
  {#if showEmbedded && embedded}
    <img class="embedded" class:fading src={embedded} alt="" style:transition-duration="{FADE_MS}ms" />
  {/if}
  {#if !ready}
    <p class="status" aria-live="polite">{tTool("view.status.loading_raw", "label")}</p>
  {/if}
</div>

<style>
  .embedded-crossfade {
    position: relative;
  }
  .embedded,
  .status {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .embedded {
    width: 100%;
    height: 100%;
    object-fit: contain;
    transition-property: opacity;
  }
  .embedded.fading {
    opacity: 0;
  }
  .status {
    inset: auto 0.5rem 0.5rem auto;
    margin: 0;
    font-size: 0.75rem;
  }
</style>
