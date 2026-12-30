<script lang="ts">
  import type { ViewTransform } from "../../canvas/transform";
  import { maskHandles, type GeometryPatch, type MaskGeometry } from "./geometry";
  import MaskHandle from "./MaskHandle.svelte";

  let { shape, oToV, orientedSize, view, update }: {
    shape: MaskGeometry;
    oToV: readonly (number | null)[];
    orientedSize: [number, number];
    view: ViewTransform;
    update: (patch: GeometryPatch) => void;
  } = $props();

  const handles = $derived(maskHandles(shape, oToV, orientedSize));
  const toolKey = $derived(shape.type === "linear" ? "edit.mask.linear" : "edit.mask.radial");
</script>

{#each handles as handle, index (handle.field)}
  <MaskHandle
    {toolKey}
    {view}
    point={handle.point}
    index={index + 1}
    move={(point) => {
      const patch = handle.patch(point);
      if (Object.keys(patch).length) update(patch);
    }}
  />
{/each}
