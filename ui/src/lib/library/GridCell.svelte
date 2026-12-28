<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import type { ImageSummary_Serialize } from "../ipc/bindings";
  import PrimaryBadge from "../batch/PrimaryBadge.svelte";
  import { t } from "../i18n";
  import Badges from "./Badges.svelte";

  let { id, item, size, column, selected, primary, focused, onpick, oncontextmenu }: {
    id: string;
    item: ImageSummary_Serialize | undefined;
    size: number;
    column: number;
    selected: boolean;
    primary: boolean;
    focused: boolean;
    oncontextmenu?: (event: MouseEvent) => void;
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
  class:primary
  aria-label={primary && item ? t("common.batch.primary_description", { name: item.filename }) : undefined}
  aria-colindex={column + 1}
  aria-selected={selected}
  style:width="{size}px"
  style:height="{size}px"
  onclick={onpick}
  {oncontextmenu}
>
  {#if item}
    <img {src} alt={item.filename} draggable="false" />
    <Badges {item} />
    {#if primary}<PrimaryBadge />{/if}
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
  div.primary[aria-selected="true"] {
    border-color: var(--text-primary);
  }
  .focused {
    outline: 2px dashed var(--accent);
    outline-offset: -5px;
  }
</style>
