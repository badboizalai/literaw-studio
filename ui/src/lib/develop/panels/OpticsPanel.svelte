<!-- Lens corrections (SPEC-P10): the matched profile, its switch and amounts, CA removal. -->
<script lang="ts">
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import { controlFactory } from "../controls/ControlFactory";
  import Slider from "../controls/Slider.svelte";
  import Toggle from "../controls/Toggle.svelte";
  import type { DevelopPanelProps } from "./register";

  /** `lensName`: the matched profile, null when the lens has none. */
  type Props = DevelopPanelProps & { lensName: string | null };
  let { catalog, store, committer, lensName }: Props = $props();

  const describe = (path: string) => controlFactory.describe(catalog.find((m) => m.path === path)!);
  const enable = $derived(describe("/lens/enable"));
  const amounts = $derived([describe("/lens/distortion"), describe("/lens/vignette")]);
  // CA is estimated from the image when there is no profile (REQ-P10-06), so it is never locked.
  const ca = $derived(describe("/lens/ca"));
  const locked = $derived(lensName === null);
  const reason = "common.empty.no_lens_profile";
</script>

<p use:help={"edit.optics.lens_profile"}>
  {tTool("edit.optics.lens_profile", "label")}: {lensName ?? t(reason)}
</p>
<!-- Slider and Toggle attach `use:help` themselves from `d.toolKey`. -->
<!-- eslint-disable-next-line literaw/require-help-key -->
<Toggle d={enable} value={store.get(enable.path)} {committer} disabled={locked} disabledReasonKey={reason} />
{#each amounts as d (d.path)}
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Slider {d} value={store.get(d.path) as number} {committer} disabled={locked} disabledReasonKey={reason} />
{/each}
<!-- eslint-disable-next-line literaw/require-help-key -->
<Toggle d={ca} value={store.get(ca.path)} {committer} />
