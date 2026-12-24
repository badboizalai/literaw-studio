<!-- Colour grading: four {h,s,l} wheels (CMP-05), then Blending and Balance as catalog sliders (P07 §6). -->
<script lang="ts">
  import ColorWheel from "../controls/ColorWheel.svelte";
  import { controlFactory } from "../controls/ControlFactory";
  import Slider from "../controls/Slider.svelte";
  import type { DevelopPanelProps } from "./register";

  let { catalog, store, committer }: DevelopPanelProps = $props();

  const WHEELS = [
    ["shadows", "edit.grading.shadows"],
    ["mids", "edit.grading.midtones"],
    ["highlights", "edit.grading.highlights"],
    ["global", "edit.grading.global"],
  ] as const;
  const meta = (path: string) => catalog.find((m) => m.path === path)!;

  const wheels = $derived(
    WHEELS.map(([group, toolKey]) => {
      const base = `/grading/${group}`;
      const leaf = (a: "h" | "s" | "l") => meta(`${base}/${a}`);
      return {
        d: controlFactory.describeWheel(base, [leaf("h"), leaf("s"), leaf("l")], toolKey),
        axes: { h: controlFactory.describe(leaf("h")), s: controlFactory.describe(leaf("s")), l: controlFactory.describe(leaf("l")) },
        value: { h: store.get(`${base}/h`) as number, s: store.get(`${base}/s`) as number, l: store.get(`${base}/l`) as number },
      };
    }),
  );
  const sliders = ["/grading/blending", "/grading/balance"].map((path) => controlFactory.describe(meta(path)));
</script>

{#each wheels as w (w.d.path)}
  <ColorWheel d={w.d} axes={w.axes} value={w.value} {committer} />
{/each}
{#each sliders as d (d.path)}
  <!-- Slider attaches `use:help` itself from `d.toolKey`. -->
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Slider {d} value={store.get(d.path) as number} {committer} />
{/each}
