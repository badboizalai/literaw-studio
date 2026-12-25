<script lang="ts">
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import { SKILL_TO_LEVEL, type SkillLevel } from "../types";

  interface Props {
    selected: SkillLevel;
    suggested: SkillLevel;
    onselect: (skill: SkillLevel) => void;
  }
  let { selected, suggested, onselect }: Props = $props();

  const LEVELS: readonly {
    id: SkillLevel;
    key: "common.onboarding.level_beginner" | "common.onboarding.level_hobbyist" | "common.onboarding.level_pro";
  }[] = [
    { id: "beginner", key: "common.onboarding.level_beginner" },
    { id: "hobbyist", key: "common.onboarding.level_hobbyist" },
    { id: "pro", key: "common.onboarding.level_pro" },
  ];

  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    const at = LEVELS.findIndex((l) => l.id === selected);
    const delta = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[event.key];
    if (delta === undefined) return;
    event.preventDefault();
    const next = LEVELS[(at + delta + LEVELS.length) % LEVELS.length];
    onselect(next.id);
    event.currentTarget.parentElement?.querySelector<HTMLElement>(`[data-skill="${next.id}"]`)?.focus();
  }
</script>

<div class="list" role="radiogroup" aria-label={t("common.onboarding.level_question")}>
  {#each LEVELS as opt (opt.id)}
    <button
      type="button"
      class="card"
      role="radio"
      aria-checked={selected === opt.id}
      tabindex={selected === opt.id ? 0 : -1}
      data-skill={opt.id}
      data-help-key={opt.key}
      use:help={opt.key}
      onclick={() => onselect(opt.id)}
      {onkeydown}
    >
      <div class="row">
        <span class="title">{tTool(opt.key, "label")}</span>
        <span class="mode">{tTool(`edit.mode.${SKILL_TO_LEVEL[opt.id]}`, "label")}</span>
        {#if opt.id === suggested}
          <span class="badge">{t("common.onboarding.level_suggested")}</span>
        {/if}
      </div>
      <span class="desc">{tTool(opt.key, "tooltip_short")}</span>
    </button>
  {/each}
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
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
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .title {
    font-weight: 600;
  }
  .mode,
  .badge,
  .desc {
    font-size: var(--fs-sm);
    color: var(--text-muted);
  }
  .badge {
    margin-left: auto;
    color: var(--accent);
  }
</style>
