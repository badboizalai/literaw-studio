<script lang="ts">
  import { choice, type SectionProps } from "./FormatSection.svelte";

  let { settings = $bindable() }: SectionProps = $props();
</script>

<!-- Q-P12-10: `export.meta.copyright` is the metadata policy control in 1.0. -->
{@render choice(
  "export.meta.copyright",
  settings.metadata.policy,
  [
    ["allExceptGps", "common.export.meta_policy.all_except_gps"],
    ["all", "common.export.meta_policy.all"],
    ["copyrightOnly", "common.export.meta_policy.copyright_only"],
    ["none", "common.export.meta_policy.none"],
  ],
  (v) => (settings.metadata.policy = v),
)}
