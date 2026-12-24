<!-- Sharpening, noise reduction, demosaic (SPEC-P09 §6, SPEC-P03 §6). -->
<script lang="ts">
  import type { ZoomPreset } from "../../canvas/zoom";
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { controlFactory } from "../controls/ControlFactory";
  import Slider from "../controls/Slider.svelte";
  import Toggle from "../controls/Toggle.svelte";
  import type { DevelopPanelProps } from "./register";

  type Props = DevelopPanelProps & {
    view: { zoomTo(preset: ZoomPreset): void };
    aiModelReady: boolean;
  };
  let { catalog, store, committer, view, aiModelReady }: Props = $props();

  // shortcut: the catalog exports no enum options yet; drop these when ParamMeta has `options`.
  const MODES = ["classic", "ai"];
  const METHODS = ["auto", "rcd", "hq", "markesteijn1", "markesteijn3"] as const;

  const meta = (path: string) => catalog.find((m) => m.path === path)!;
  /** `toolKey` names the leaves the catalog has no key for. */
  const slider = (path: string, toolKey?: ToolKey) => {
    const d = controlFactory.describe(meta(path));
    return { ...d, toolKey: toolKey ?? d.toolKey };
  };
  const sliders = $derived([
    ...["amount", "radius", "detail", "mask"].map((leaf) => slider(`/sharpen/${leaf}`)),
    slider("/denoise/luma"),
    slider("/denoise/luma_detail", "edit.detail.denoise_luma_detail"),
    slider("/denoise/chroma"),
  ]);
  const strength = $derived(slider("/denoise/ai_strength", "edit.detail.ai_denoise_strength"));
  const mode = $derived(controlFactory.describe({ ...meta("/denoise/mode"), options: MODES }, { kind: "toggle" }));
  const method = $derived(store.get("/demosaic/method"));
  const ai = $derived(store.get("/denoise/mode") === "ai");
</script>

<button
  type="button"
  data-help-key="edit.detail.view_100"
  use:help={"edit.detail.view_100"}
  onclick={() => view.zoomTo("actual")}
  >{tTool("edit.detail.view_100", "label")}</button
>
{#each sliders as d (d.path)}
  <!-- Slider and Toggle attach `use:help` themselves from `d.toolKey`. -->
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Slider {d} value={store.get(d.path) as number} {committer} />
{/each}
<!-- Only turning AI on needs the model; a photo that already uses it can still switch it off. -->
<!-- eslint-disable-next-line literaw/require-help-key -->
<Toggle
  d={mode}
  value={store.get(mode.path)}
  {committer}
  disabled={!aiModelReady && !ai}
  disabledReasonKey="common.error.model_required"
/>
{#if ai}
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Slider d={strength} value={store.get(strength.path) as number} {committer} />
{/if}
<!-- Not Select.svelte: it reads `<key>.option.<value>`, but the option labels here are sibling tool keys. -->
<label use:help={"edit.detail.demosaic_method"}>
  {tTool("edit.detail.demosaic_method", "label")}
  <select
    data-help-key="edit.detail.demosaic_method"
    onchange={(e) => committer.push("/demosaic/method", METHODS[e.currentTarget.selectedIndex])}>
    {#each METHODS as option (option)}
      <option selected={option === method}>{tTool(`edit.detail.demosaic_method_${option}`, "label")}</option>
    {/each}
  </select>
</label>

<style>
  label {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
</style>
