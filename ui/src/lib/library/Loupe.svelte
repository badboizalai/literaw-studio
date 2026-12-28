<!-- One large image with filmstrip and Info panel (SPEC-U02 REQ-U02-16, plan §2.6). -->
<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import { commands, type ImageSummary_Serialize } from "../ipc/bindings";
  import Badges from "./Badges.svelte";
  import Filmstrip from "./Filmstrip.svelte";
  import InfoPanel from "./InfoPanel.svelte";

  let { items, index, onindex, onclose }: {
    items: readonly (ImageSummary_Serialize | undefined)[];
    index: number;
    onindex: (index: number) => void;
    onclose: () => void;
  } = $props();

  const EDGE = 2560; // LOUPE_EDGE of the host's preview cache
  const item = $derived(items[index]);
  let info = $state(false);
  let root = $state<HTMLElement>();
  let loaded = $state.raw<string>();
  onMount(() => root?.focus());

  const url = (route: "thumb" | "preview", id: string, edge: number) =>
    `${convertFileSrc(route, "literaw")}/${id}/${edge}`;

  // Two ahead and one behind, as a string so badge updates do not send it again.
  const neighbours = $derived(
    [index + 1, index + 2, index - 1].map((i) => items[i]?.imageId).filter(Boolean).join(),
  );
  $effect(() => {
    if (neighbours) commands.libPrefetch(neighbours.split(",")).catch(console.warn);
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.code !== "Escape" || event.defaultPrevented) return;
    event.preventDefault();
    onclose();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class="loupe" data-loupe role="region" aria-label={tTool("library.view.loupe", "label")} tabindex="0"
  bind:this={root} {onkeydown}>
  <div class="bar">
    <button type="button" data-help-key="library.view.grid" use:help={"library.view.grid"} onclick={onclose}>
      {tTool("library.view.grid", "label")}
    </button>
    <button type="button" data-help-key="library.view.loupe" use:help={"library.view.loupe"} disabled={index <= 0}
      onclick={() => onindex(index - 1)}>{t("common.button.back")}</button>
    <button type="button" data-help-key="library.view.loupe" use:help={"library.view.loupe"}
      disabled={index >= items.length - 1} onclick={() => onindex(index + 1)}>{t("common.button.next")}</button>
    <button type="button" aria-pressed={info} data-help-key="library.view.info" use:help={"library.view.info"}
      onclick={() => (info = !info)}>{tTool("library.view.info", "label")}</button>
  </div>
  <div class="body">
    <div class="stage">
      {#if item}
        {#key item.imageId}
          <!-- The cached 1024 px thumbnail until the screen-size preview arrives. -->
          {#if loaded !== item.imageId}<img data-placeholder src={url("thumb", item.imageId, 1024)} alt="" />{/if}
          <img data-preview src={url("preview", item.imageId, EDGE)} alt={item.filename} draggable="false"
            class:pending={loaded !== item.imageId} onload={() => (loaded = item.imageId)} />
        {/key}
        <Badges {item} />
      {/if}
    </div>
    {#if info && item}
      {#key item.imageId}
        <InfoPanel imageId={item.imageId} revision="{item.rating} {item.label}" />
      {/key}
    {/if}
  </div>
  <Filmstrip {items} {index} {onindex} />
</div>

<style>
  .loupe {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-canvas-dark);
  }
  .bar {
    display: flex;
    gap: 0.5rem;
    padding: 0.25rem 0.5rem;
    background: var(--bg-panel);
  }
  button {
    min-height: 24px;
  }
  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .stage {
    position: relative;
    flex: 1;
    min-width: 0;
  }
  img {
    position: absolute;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .pending {
    opacity: 0;
  }
</style>
