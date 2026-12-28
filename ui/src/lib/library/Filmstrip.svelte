<!-- Neighbours of the loupe image (SPEC-U02 REQ-U02-16). -->
<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { help } from "../help/help.action";
  import { tTool } from "../i18n";
  import type { ImageSummary_Serialize } from "../ipc/bindings";

  let { items, index, onindex }: {
    items: readonly (ImageSummary_Serialize | undefined)[];
    index: number;
    onindex: (index: number) => void;
  } = $props();

  // A window instead of a virtualizer: the current image is always in the middle.
  const SPAN = 15;
  const first = $derived(Math.max(0, index - SPAN));
  const shown = $derived(items.slice(first, index + SPAN + 1));
  let strip = $state<HTMLElement>();

  $effect(() => {
    void index;
    strip?.querySelector('[aria-current="true"]')?.scrollIntoView?.({ inline: "center", block: "nearest" });
  });

  const src = (item: ImageSummary_Serialize) =>
    `${convertFileSrc("thumb", "literaw")}/${item.imageId}/256${item.thumbEtag ? `?v=${item.thumbEtag}` : ""}`;
</script>

<div class="strip" role="group" aria-label={tTool("library.view.filmstrip", "label")} bind:this={strip}>
  {#each shown as item, i (item?.imageId ?? first + i)}
    {#if item}
      <button type="button" aria-current={first + i === index ? "true" : undefined} data-help-key="library.view.filmstrip"
        use:help={"library.view.filmstrip"} onclick={() => onindex(first + i)}>
        <img src={src(item)} alt={item.filename} draggable="false" />
      </button>
    {/if}
  {/each}
</div>

<style>
  .strip {
    display: flex;
    gap: 2px;
    overflow-x: auto;
  }
  button {
    flex: none;
    width: 5rem;
    height: 4rem;
    padding: 2px;
    border: 2px solid transparent;
    background: none;
  }
  [aria-current="true"] {
    border-color: var(--accent);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
</style>
