<script lang="ts">
  import { help } from "../../help/help.action";
  import CoachReset from "../../onboarding/CoachReset.svelte";
  import { t, tTool } from "../../i18n";
  import type { SettingsPatch } from "../../ipc/bindings";
  import { LiteRawError } from "../../ipc/client";
  import { dialogs } from "../../shell/hosts/DialogHost.svelte";
  import { settings, setSettings } from "../store.svelte";

  const modes = ["on", "shift", "off"] as const;
  const mode = $derived(settings.value?.tooltip.mode ?? "on");
  const delay = $derived(settings.value?.tooltip.delay_ms ?? 400);
  let error = $state<LiteRawError>();

  async function save(patch: SettingsPatch, control?: HTMLInputElement | HTMLSelectElement, previous?: string) {
    error = undefined;
    try {
      await setSettings(patch);
    } catch (cause) {
      if (!(cause instanceof LiteRawError)) throw cause;
      error = cause;
      if (control && previous !== undefined) control.value = previous;
    }
  }

  function changeDelay(input: HTMLInputElement) {
    if (!input.validity.valid) {
      input.value = String(delay);
      return;
    }
    void save({ tooltip: { delay_ms: input.valueAsNumber } }, input, String(delay));
  }

  async function reset() {
    if (await dialogs.confirm({
      titleKey: "common.settings.section.hints",
      bodyKey: "common.settings.reset_confirm",
      primaryKey: "common.settings.reset_section.label",
      cancelKey: "common.button.cancel",
      danger: true,
    })) {
      await save({ tooltip: { mode: "on", delay_ms: 400 } });
    }
  }
</script>

<div class="settings-controls">
  <label>
    {tTool("common.settings.tooltip_mode", "label")}
    <select
      value={mode}
      disabled={!settings.value}
      data-help-key="common.settings.tooltip_mode"
      {@attach (node) => help(node, "common.settings.tooltip_mode").destroy}
      onchange={({ currentTarget }) => save({ tooltip: { mode: currentTarget.value } }, currentTarget, mode)}
    >
      {#each modes as option (option)}
        <option value={option}>{t(`common.settings.tooltip_mode_option.${option}`)}</option>
      {/each}
    </select>
  </label>
  <label>
    {tTool("common.settings.tooltip_delay", "label")}
    <input
      type="number"
      min="0"
      max="2000"
      step="1"
      required
      value={delay}
      disabled={!settings.value}
      data-help-key="common.settings.tooltip_delay"
      {@attach (node) => help(node, "common.settings.tooltip_delay").destroy}
      onchange={({ currentTarget }) => changeDelay(currentTarget)}
    />
  </label>
  <button
    type="button"
    disabled={!settings.value}
    data-help-key="common.settings.reset_section"
    {@attach (node) => help(node, "common.settings.reset_section").destroy}
    onclick={reset}
  >{tTool("common.settings.reset_section", "label")}</button>
  <CoachReset />
  {#if error}<p role="alert">{error.toMessage(t)}</p>{/if}
</div>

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
  select, input, button {
    font: inherit;
    max-width: 100%;
  }
</style>
