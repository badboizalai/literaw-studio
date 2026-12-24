<!-- HSL: one tab per H/S/L, 8 bands each. Each slider is keyed by its band, so label and tooltip name the colour. -->
<script lang="ts">
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
  import { controlFactory } from "../controls/ControlFactory";
  import Slider from "../controls/Slider.svelte";
  import type { DevelopPanelProps } from "./register";

  let { catalog, store, committer }: DevelopPanelProps = $props();

  const TABS = [
    ["h", "edit.hsl.hue"],
    ["s", "edit.hsl.saturation"],
    ["l", "edit.hsl.luminance"],
  ] as const;
  const BANDS = ["red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta"] as const;
  const id = $props.id();

  let tab = $state(0);
  const sliders = $derived(
    BANDS.map((band) => ({
      ...controlFactory.describe(catalog.find((m) => m.path === `/hsl/${band}/${TABS[tab][0]}`)!),
      toolKey: `edit.hsl.${band}` as const,
    })),
  );

  function onkeydown(e: KeyboardEvent & { currentTarget: HTMLElement }) {
    const move = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!move) return;
    e.preventDefault();
    tab = (tab + move + TABS.length) % TABS.length;
    e.currentTarget.parentElement!.querySelectorAll("button")[tab].focus();
  }
</script>

<div role="tablist">
  {#each TABS as [leaf, key], i (leaf)}
    <button
      type="button"
      role="tab"
      id="{id}-{leaf}"
      aria-selected={i === tab}
      aria-controls="{id}-panel"
      tabindex={i === tab ? 0 : -1}
      use:help={key}
      data-help-key={key}
      onclick={() => (tab = i)}
      {onkeydown}>{tTool(key, "label")}</button
    >
  {/each}
</div>
<div role="tabpanel" id="{id}-panel" aria-labelledby="{id}-{TABS[tab][0]}">
  {#each sliders as d (d.path)}
    <!-- Slider and Toggle attach `use:help` themselves from `d.toolKey`. -->
    <!-- eslint-disable-next-line literaw/require-help-key -->
    <Slider {d} value={store.get(d.path) as number} {committer} />
  {/each}
</div>

<style>
  button {
    border: 1px solid var(--border);
    background: none;
    color: inherit;
    font: inherit;
  }
  button[aria-selected="true"] {
    background: var(--bg-hover);
    font-weight: 700;
    text-decoration: underline;
  }
</style>
