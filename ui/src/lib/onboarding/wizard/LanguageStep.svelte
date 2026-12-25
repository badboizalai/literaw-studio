<script lang="ts">
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import type { Locale } from "../../ipc/bindings";

  interface Props {
    selected: Locale;
    osLocale?: string;
    onselect: (locale: Locale) => void;
  }
  let { selected, osLocale, onselect }: Props = $props();

  const options: readonly { id: Locale; key: "common.onboarding.lang_vi" | "common.onboarding.lang_en" }[] = [
    { id: "vi", key: "common.onboarding.lang_vi" },
    { id: "en", key: "common.onboarding.lang_en" },
  ];

  const showEnHint = $derived.by(() => {
    const lang = osLocale ?? (typeof navigator !== "undefined" ? navigator.language : "vi");
    return !lang.toLowerCase().startsWith("vi");
  });

  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    const at = options.findIndex((o) => o.id === selected);
    const delta = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[event.key];
    if (delta === undefined) return;
    event.preventDefault();
    const next = options[(at + delta + options.length) % options.length];
    onselect(next.id);
    event.currentTarget.parentElement?.querySelector<HTMLElement>(`[data-locale="${next.id}"]`)?.focus();
  }
</script>

<div class="cards" role="radiogroup" aria-label={t("common.onboarding.choose_language")}>
  {#each options as opt (opt.id)}
    <button
      type="button"
      class="card"
      role="radio"
      aria-checked={selected === opt.id}
      tabindex={selected === opt.id ? 0 : -1}
      data-locale={opt.id}
      data-help-key={opt.key}
      use:help={opt.key}
      onclick={() => onselect(opt.id)}
      {onkeydown}
    >
      <span class="title">{tTool(opt.key, "label")}</span>
      {#if opt.id === "en" && showEnHint}
        <span class="badge">{t("common.onboarding.lang_os_hint")}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .cards {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-3);
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-1);
    padding: var(--sp-4);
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
  .title {
    font-weight: 600;
  }
  .badge {
    font-size: var(--fs-sm);
    color: var(--text-muted);
  }
</style>
