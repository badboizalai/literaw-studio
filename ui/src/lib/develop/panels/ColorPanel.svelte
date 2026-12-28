<!-- Vibrance and saturation (SPEC-P05), built from the manifest. -->
<script lang="ts">
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
  import { controlFactory } from "../controls/ControlFactory";
  import Slider from "../controls/Slider.svelte";
  import type { ParamCommitter } from "../params/commit";
  import { panelManifest, type DevelopPanelProps } from "./register";

  type Props = DevelopPanelProps & { committer: Pick<ParamCommitter, "reset"> };
  let { catalog, store, committer }: Props = $props();

  const panel = panelManifest("edit.color");
  const paths = (panel.groups as { items: { path: string }[] }[]).flatMap((g) => g.items.map((item) => item.path));
  const sliders = $derived(paths.map((path) => controlFactory.describe(catalog.find((m) => m.path === path)!)));
</script>

<button
  type="button"
  data-help-key="edit.panel.reset"
  use:help={"edit.panel.reset"}
  onclick={() => void committer.reset("section", panel.resetSections)}>{tTool("edit.panel.reset", "label")}</button
>
{#each sliders as d (d.path)}
  <!-- Slider attaches `use:help` itself from `d.toolKey`. -->
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Slider {d} value={store.get(d.path) as number} {committer} />
{/each}
