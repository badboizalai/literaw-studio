<!-- Point curve, parametric and Fade (SPEC-U03 §6, CMP-04). The editor reads only the /curve/ leaves. -->
<script lang="ts">
  import CurveEditor from "../controls/CurveEditor.svelte";
  import type { HistogramData } from "../histogram/decode";
  import type { DevelopPanelProps } from "./register";

  type Props = DevelopPanelProps & { histogram?: HistogramData | null };
  let { catalog, store, committer, histogram = null }: Props = $props();

  const curveCatalog = $derived(catalog.filter((m) => m.path.startsWith("/curve/")));
</script>

<CurveEditor catalog={curveCatalog} {store} {committer} {histogram} />
