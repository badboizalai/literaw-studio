<script lang="ts">
  import { help } from "../../help/help.action";
  import { available, locale, t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import type { SettingsPatch } from "../../ipc/bindings";
  import { LiteRawError } from "../../ipc/client";
  import { dialogs } from "../../shell/hosts/DialogHost.svelte";
  import { settings, setSettings } from "../store.svelte";

  const languages = available().filter(({ release }) => release);
  const themes = ["dark", "light", "auto"] as const;
  const scales = [1, 1.25, 1.5] as const;
  const backgrounds = ["dark", "gray18", "light"] as const;
  const percent = $derived(new Intl.NumberFormat(locale.current, { style: "percent" }));
  let error = $state<LiteRawError>();

  async function save(patch: SettingsPatch, control?: HTMLSelectElement, previous?: string) {
    error = undefined;
    try {
      await setSettings(patch);
    } catch (cause) {
      if (!(cause instanceof LiteRawError)) throw cause;
      error = cause;
      if (control && previous !== undefined) control.value = previous;
    }
  }

  async function reset() {
    if (await dialogs.confirm({
      titleKey: "common.settings.section.general",
      bodyKey: "common.settings.reset_confirm",
      primaryKey: "common.settings.reset_section.label",
      cancelKey: "common.button.cancel",
      danger: true,
    })) {
      await save({ locale: "vi", theme: "dark", ui: { font_scale: 1, canvas_bg: "dark" } });
    }
  }
</script>

<div class="settings-controls">
  {@render choice("common.settings.language_picker", locale.current,
    languages.map(({ id, name }) => ({ value: id, label: name })), (locale) => ({ locale }))}
  {@render choice("common.settings.theme", settings.value?.theme ?? "dark",
    themes.map((theme) => ({ value: theme, label: t(`common.settings.theme_option.${theme}`) })), (theme) => ({ theme }))}
  {@render choice("common.settings.font_scale", String(settings.value?.ui.font_scale ?? 1),
    scales.map((scale) => ({ value: String(scale), label: percent.format(scale) })),
    (scale) => ({ ui: { font_scale: Number(scale) } }))}
  {@render choice("common.settings.canvas_bg", settings.value?.ui.canvas_bg ?? "dark",
    backgrounds.map((bg) => ({ value: bg, label: t(`common.settings.canvas_bg_option.${bg}`) })),
    (canvas_bg) => ({ ui: { canvas_bg } }))}
  <button
    type="button"
    disabled={!settings.value}
    data-help-key="common.settings.reset_section"
    {@attach (node) => help(node, "common.settings.reset_section").destroy}
    onclick={reset}
  >{tTool("common.settings.reset_section", "label")}</button>
  {#if error}<p role="alert">{error.toMessage(t)}</p>{/if}
</div>

{#snippet choice(key: ToolKey, value: string, options: { value: string; label: string }[], patch: (v: string) => SettingsPatch)}
  <label>
    {tTool(key, "label")}
    <select
      {value}
      disabled={!settings.value}
      data-help-key={key}
      {@attach (node) => help(node, key).destroy}
      onchange={({ currentTarget }) => save(patch(currentTarget.value), currentTarget, value)}
    >
      {#each options as option (option.value)}
        <option value={option.value}>{option.label}</option>
      {/each}
    </select>
  </label>
{/snippet}

<style>
  .settings-controls {
    display: grid;
    gap: var(--sp-4);
    justify-items: start;
  }
  label {
    display: grid;
    gap: var(--sp-1);
    min-width: 0;
    max-width: 100%;
  }
  select, button {
    font: inherit;
    max-width: 100%;
  }
</style>
