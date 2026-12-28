<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import type { ImageSummary_Serialize } from "../ipc/bindings";
  import Badges from "./Badges.svelte";

  let { id, item, size, column, selected, focused, onpick }: {
    id: string;
    item: ImageSummary_Serialize | undefined;
    size: number;
    column: number;
    selected: boolean;
    focused: boolean;
    onpick: (event: MouseEvent) => void;
  } = $props();

  // thumb-protocol.md §1, §4.
  const src = $derived.by(() => {
    if (!item) return undefined;
    const edge = size * devicePixelRatio <= 256 ? 256 : 1024;
    const query = item.thumbEtag ? `?v=${item.thumbEtag}` : "";
    return `${convertFileSrc("thumb", "literaw")}/${item.imageId}/${edge}${query}`;
  });
</script>

<!-- Keys are handled by the grid through aria-activedescendant. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
<div
  {id}
  role="gridcell"
  class:focused
  aria-colindex={column + 1}
  aria-selected={selected}
  style:width="{size}px"
  style:height="{size}px"
  onclick={onpick}
>
  {#if item}
    <img {src} alt={item.filename} draggable="false" />
    <Badges {item} />
  {/if}
</div>

<style>
  div {
    position: relative;
    box-sizing: border-box;
    padding: 4px;
    border: 2px solid transparent;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  [aria-selected="true"] {
    border-color: var(--accent);
    border-style: solid;
  }
  .focused {
    outline: 2px dashed var(--accent);
    outline-offset: -5px;
  }
</style>
