<!-- Cell badges (REQ-U02-11): each differs by shape, not only colour. -->
<script lang="ts">
  import { t } from "../i18n";
  import type { ImageSummary_Serialize } from "../ipc/bindings";

  let { item }: { item: ImageSummary_Serialize } = $props();

  const LABEL_SHAPES = { red: "●", yellow: "▲", green: "■", blue: "◆", purple: "⬟" } as const;
  const badges = $derived(
    [
      item.rating > 0 && { name: "rating", text: `★${item.rating}`, label: t("common.library_filter.rating_stars", { stars: item.rating }) },
      item.flag === "pick" && { name: "pick", text: "⚑", label: t("common.library_filter.flag_pick") },
      item.flag === "reject" && { name: "reject", text: "✕", label: t("common.library_filter.flag_reject") },
      item.label && { name: `label-${item.label}`, text: LABEL_SHAPES[item.label], label: t(`common.library_filter.label_${item.label}`) },
      item.edited && { name: "edited", text: "✎", label: t("common.library_filter.edited_yes") },
      item.errorCode && { name: "error", text: "⚠", label: t("common.library_grid.error") },
    ].filter((b) => !!b),
  );
</script>

<span class="badges">
  {#each badges as badge (badge.name)}
    <span role="img" data-badge={badge.name} aria-label={badge.label}>{badge.text}</span>
  {/each}
</span>

<style>
  .badges {
    position: absolute;
    inset: auto 0 0 0;
    display: flex;
    gap: 0.25rem;
  }
  [data-badge] {
    padding: 0 0.2rem;
    background: var(--bg-panel);
  }
  [data-badge="label-red"] { color: #e5484d; }
  [data-badge="label-yellow"] { color: #e2b714; }
  [data-badge="label-green"] { color: #30a46c; }
  [data-badge="label-blue"] { color: #3e8ede; }
  [data-badge="label-purple"] { color: #8e4ec6; }
</style>
