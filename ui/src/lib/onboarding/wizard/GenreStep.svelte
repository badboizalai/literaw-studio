<script lang="ts">
  import { help } from "../../help/help.action";
  import { t } from "../../i18n";
  import type { Genre } from "../types";

  interface Props {
    selected: readonly Genre[];
    ontoggle: (genre: Genre) => boolean;
  }
  let { selected, ontoggle }: Props = $props();

  const GENRES: readonly { id: Genre; icon: string }[] = [
    { id: "portrait", icon: "🙂" },
    { id: "wedding", icon: "💍" },
    { id: "yearbook", icon: "🎓" },
    { id: "studio", icon: "💡" },
    { id: "travel", icon: "🧭" },
    { id: "street", icon: "🏙" },
    { id: "social", icon: "📱" },
    { id: "product", icon: "☕" },
  ];

  let limitNotice = $state(false);

  function toggle(genre: Genre) {
    const ok = ontoggle(genre);
    limitNotice = !ok;
  }
</script>

<p class="hint">{t("common.onboarding.genre_hint")}</p>
<div class="grid" role="group" aria-label={t("common.onboarding.choose_genre")}>
  {#each GENRES as { id, icon } (id)}
    {@const checked = selected.includes(id)}
    <button
      type="button"
      class="card"
      role="checkbox"
      aria-checked={checked}
      data-genre={id}
      data-help-key="common.onboarding.genre_card"
      use:help={"common.onboarding.genre_card"}
      onclick={() => toggle(id)}
    >
      <span class="icon" aria-hidden="true">{icon}</span>
      <span>{t(`common.genre.${id}`)}</span>
    </button>
  {/each}
</div>
{#if limitNotice}
  <p class="notice" role="status" aria-live="polite">{t("common.onboarding.genre_max")}</p>
{/if}

<style>
  .hint {
    margin: 0 0 var(--sp-3);
    color: var(--text-muted);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-2);
  }
  .card {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--bg-panel);
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  .card[aria-checked="true"] {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .notice {
    margin: var(--sp-2) 0 0;
    color: var(--warning);
    font-size: var(--fs-sm);
  }
</style>
