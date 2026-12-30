<script lang="ts">
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import {
    commands,
    type AppInfo_Serialize,
    type MemoryStats,
    type PreviewQualitySetting,
    type SettingsPatch,
  } from "../../ipc/bindings";
  import { LiteRawError, unwrap } from "../../ipc/client";
  import { dialogs } from "../../shell/hosts/DialogHost.svelte";
  import GpuPicker from "./GpuPicker.svelte";
  import { settings, setSettings } from "../store.svelte";

  const qualities: readonly PreviewQualitySetting[] = ["auto", "low", "medium", "high"];
  const LOW_RAM_THRESHOLD_MB = 12288;

  const quality = $derived(settings.value?.performance.preview_quality ?? "auto");
  const threads = $derived(settings.value?.performance.threads ?? 0);
  const maxSessions = $derived(settings.value?.performance.max_sessions ?? 3);

  let memStats = $state<MemoryStats>();
  let appInfo = $state<AppInfo_Serialize>();
  let error = $state<LiteRawError>();
  let gpuPicker: ReturnType<typeof GpuPicker>;
  let gpuLocked = $state(false);

  $effect(() => {
    let active = true;
    Promise.allSettled([
      unwrap(commands.devMemoryStats()),
      unwrap(commands.appGetInfo()),
    ]).then(([mem, info]) => {
      if (!active) return;
      if (mem.status === "fulfilled") memStats = mem.value;
      if (info.status === "fulfilled") appInfo = info.value;
    });
    return () => {
      active = false;
    };
  });

  function clampInt(raw: number, min: number, max: number): number {
    return Math.min(max, Math.max(min, Math.round(raw)));
  }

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

  function changeClamped(
    input: HTMLInputElement,
    min: number,
    max: number,
    previous: number,
    build: (value: number) => SettingsPatch,
  ) {
    const parsed = input.valueAsNumber;
    if (!Number.isFinite(parsed)) {
      input.value = String(previous);
      return;
    }
    const clamped = clampInt(parsed, min, max);
    input.value = String(clamped);
    void save(build(clamped), input, String(previous));
  }

  async function reset() {
    if (await dialogs.confirm({
      titleKey: "common.settings.section.performance",
      bodyKey: "common.settings.reset_confirm",
      primaryKey: "common.settings.reset_section.label",
      cancelKey: "common.button.cancel",
      danger: true,
    })) {
      await save({ performance: { preview_quality: "auto", threads: 0, max_sessions: 3 } });
      if (!error) await gpuPicker.reset();
    }
  }
</script>

<div class="settings-controls">
  <GpuPicker bind:this={gpuPicker} bind:locked={gpuLocked} />
  <label>
    {tTool("common.settings.performance.preview_quality", "label")}
    <select
      value={quality}
      disabled={!settings.value}
      data-help-key="common.settings.performance.preview_quality"
      {@attach (node) => help(node, "common.settings.performance.preview_quality").destroy}
      onchange={({ currentTarget }) =>
        save({ performance: { preview_quality: currentTarget.value as PreviewQualitySetting } }, currentTarget, quality)}
    >
      {#each qualities as option (option)}
        <option value={option}>{t(`common.settings.preview_quality_option.${option}`)}</option>
      {/each}
    </select>
  </label>

  <div class="field">
    <label>
      {tTool("common.settings.performance.threads", "label")}
      <input
        type="number"
        min="0"
        max="64"
        step="1"
        required
        value={threads}
        disabled={!settings.value}
        aria-describedby="performance-threads-hint"
        data-help-key="common.settings.performance.threads"
        {@attach (node) => help(node, "common.settings.performance.threads").destroy}
        onchange={({ currentTarget }) =>
          changeClamped(currentTarget, 0, 64, threads, (value) => ({ performance: { threads: value } }))}
      />
    </label>
    <small id="performance-threads-hint">{t("common.settings.performance_hint.threads_auto")}</small>
  </div>

  <label>
    {tTool("common.settings.performance.max_sessions", "label")}
    <input
      type="number"
      min="1"
      max="3"
      step="1"
      required
      value={maxSessions}
      disabled={!settings.value}
      data-help-key="common.settings.performance.max_sessions"
      {@attach (node) => help(node, "common.settings.performance.max_sessions").destroy}
      onchange={({ currentTarget }) =>
        changeClamped(currentTarget, 1, 3, maxSessions, (value) => ({ performance: { max_sessions: value } }))}
    />
  </label>

  {#if memStats}
    <p class="hint">
      {#if appInfo}
        {t("common.settings.performance_hint.memory_usage", {
          ramUsedMb: memStats.ramUsedMb,
          vramUsedMb: memStats.vramUsedMb,
          ramTotalGb: Math.round(appInfo.ramMb / 1024),
          cpuCores: appInfo.cpuCores,
        })}
      {:else}
        {t("common.settings.performance_hint.memory_usage_no_info", {
          ramUsedMb: memStats.ramUsedMb,
          vramUsedMb: memStats.vramUsedMb,
        })}
      {/if}
    </p>
  {/if}

  {#if appInfo && appInfo.ramMb < LOW_RAM_THRESHOLD_MB}
    <p class="hint">{t("common.settings.performance_hint.low_ram_limit")}</p>
  {/if}

  <button
    type="button"
    disabled={!settings.value || gpuLocked}
    data-help-key="common.settings.reset_section"
    {@attach (node) => help(node, "common.settings.reset_section").destroy}
    onclick={reset}
  >{tTool("common.settings.reset_section", "label")}</button>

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
  .hint, small {
    margin: 0;
    color: var(--fg-muted, inherit);
    font-size: 0.875em;
  }
  select, input, button {
    font: inherit;
    max-width: 100%;
  }
</style>
