<script module lang="ts">
  import type { ToolKey } from "../i18n/keys.gen";
  import type { ExportSettings_Serialize as Settings } from "../ipc/bindings";

  /** Keeps Tab inside the dialog that handles the event. */
  export function trapTab(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    const all = [...event.currentTarget.querySelectorAll<HTMLElement>("button, input, select")];
    const [from, to] = event.shiftKey ? [all[0], all.at(-1)] : [all.at(-1), all[0]];
    if (document.activeElement !== from && document.activeElement !== event.currentTarget) return;
    event.preventDefault();
    to?.focus();
  }

  const DEFAULTS: Settings = {
    format: { kind: "jpeg", quality: 92, subsampling: "auto", progressive: false },
    colorSpace: "srgb",
    embedIcc: true,
    resize: { mode: { kind: "none" }, allowUpscale: false, dpi: 300 },
    sharpen: { for: "screen", amount: "standard", skinProtect: true },
    metadata: { policy: "allExceptGps" },
    destination: { kind: "sameAsSource" },
    filenameTemplate: "{original}",
    overwrite: "rename",
    presetId: null,
  };

  // Answer within 300 ms of a change (REQ-P12-25), trial encode included.
  const DEBOUNCE_MS = 150;

  /** JSON Pointer prefix in `E_INVALID_ARG` -> the control to name. */
  const FIELDS: [string, ToolKey][] = [
    ["/format/quality", "export.file.quality"],
    ["/format", "export.file.format"],
    ["/colorSpace", "export.color.space"],
    ["/resize/dpi", "export.size.dpi"],
    ["/resize", "export.size.resize"],
    ["/destination", "export.file.destination"],
    ["/filenameTemplate", "export.file.naming"],
  ];
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import meta from "../../../../locales/_meta.json";
  import { help } from "../help/help.action";
  import { locale, t, tTool } from "../i18n";
  import { formatBytes } from "../i18n/format";
  import { commands, type IpcError, type LowSpace, type PresetEntry_Serialize as Preset } from "../ipc/bindings";
  import { LiteRawError, unwrap } from "../ipc/client";
  import { fold } from "../text/fold";
  import DestinationSection from "./DestinationSection.svelte";
  import FormatSection from "./FormatSection.svelte";
  import MetaSection from "./MetaSection.svelte";
  import SizeSection from "./SizeSection.svelte";

  interface Props {
    imageIds: string[];
    onclose: () => void;
    /** `exp_start` (T-P12-11). Until it is passed in, the export button is disabled. */
    onstart?: (settings: Settings) => Promise<unknown>;
  }
  let { imageIds, onclose, onstart }: Props = $props();

  // shortcut: always opens with the defaults; read `settings.export` once it has an IPC command (REQ-P12-27).
  let settings = $state(structuredClone(DEFAULTS));
  let presets = $state.raw<Preset[]>([]);
  let presetName = $state("");
  let estimate = $state.raw<{ bytes: number; seconds: number } | null>(null);
  let lowSpace = $state.raw<LowSpace | null>(null);
  let firstName = $state("");
  let invalid = $state.raw<IpcError | null>(null);
  let failed = $state.raw<IpcError | null>(null);
  let starting = $state(false);

  const intl = $derived(meta[locale.current as keyof typeof meta].intl);
  const problem = $derived(invalid ?? failed);
  const canStart = $derived(!!onstart && imageIds.length > 0 && !invalid && !starting);
  const preset = $derived(presets.find((p) => p.id === settings.presetId));
  const slug = $derived(fold(presetName).replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 64));

  function message(e: IpcError): string {
    const path = String(e.params?.path ?? "");
    const field = FIELDS.find(([prefix]) => path.startsWith(prefix));
    return t(e.messageKey, field ? { ...e.params, path: tTool(field[1], "label") } : (e.params ?? undefined));
  }

  function duration(seconds: number): string {
    const [value, unit] = seconds < 60 ? [seconds, "second"] : [seconds / 60, "minute"];
    const format = new Intl.NumberFormat(intl, { style: "unit", unit, unitDisplay: "long", maximumFractionDigits: 0 });
    return format.format(Math.max(1, value));
  }

  /** The IPC error of a failed call; anything else is a bug and goes on. */
  function ipcOf(e: unknown): IpcError {
    if (e instanceof LiteRawError) return e.ipc;
    throw e;
  }

  let asked = 0;
  $effect(() => {
    const sent = $state.snapshot(settings);
    const ids = imageIds;
    const id = ++asked;
    if (!ids.length) return;
    const timer = setTimeout(async () => {
      const [size, name] = await Promise.allSettled([
        unwrap(commands.expEstimate(ids, sent)),
        unwrap(commands.expPreviewName(ids[0], sent)),
      ]);
      if (id !== asked) return;
      const { bytes = null, seconds = null } = size.status === "fulfilled" ? size.value : {};
      estimate = bytes !== null && seconds !== null ? { bytes, seconds } : null;
      lowSpace = size.status === "fulfilled" ? size.value.lowSpace : null;
      firstName = name.status === "fulfilled" ? name.value.name : "";
      // Other errors only mean that there is nothing to show yet (image not rendered or not open).
      const errors = [name, size].flatMap((r) => (r.status === "rejected" ? [ipcOf(r.reason)] : []));
      invalid = errors.find((e) => e.code === "E_INVALID_ARG") ?? null;
    }, DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  async function start() {
    if (!canStart || !onstart) return;
    starting = true;
    failed = null;
    try {
      await onstart($state.snapshot(settings));
      onclose();
    } catch (e) {
      failed = ipcOf(e);
    } finally {
      starting = false;
    }
  }

  const loadPresets = async () => (presets = await unwrap(commands.expPresetList()));

  function choosePreset(id: string) {
    const chosen = presets.find((p) => p.id === id);
    if (chosen) settings = structuredClone(chosen.settings);
    settings.presetId = chosen?.id ?? null;
  }

  async function savePreset() {
    if (!slug) return;
    failed = null;
    try {
      const id = slug;
      await unwrap(commands.expPresetSave({ id, builtin: false, settings: { ...$state.snapshot(settings), presetId: id } }));
      await loadPresets();
      settings.presetId = id;
      presetName = "";
    } catch (e) {
      failed = ipcOf(e);
    }
  }

  async function deletePreset(id: string) {
    failed = null;
    try {
      await unwrap(commands.expPresetDelete(id));
      await loadPresets();
      settings.presetId = null;
      // The delete button is gone; keep the focus in the dialog.
      document.getElementById("export.preset.manage")?.focus();
    } catch (e) {
      failed = ipcOf(e);
    }
  }

  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation(); // shell shortcuts must not act behind the dialog
    if (event.isComposing || event.keyCode === 229) return;
    const target = event.target as HTMLElement;
    if (event.key === "Tab") return trapTab(event);
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    } else if (event.key === "Enter" && !(target instanceof HTMLButtonElement) && !target.matches(":invalid")) {
      event.preventDefault();
      void (target.id === "export.preset.save" ? savePreset() : start());
    }
  }

  onMount(() => {
    const opener = document.activeElement;
    document.getElementById("export.file.format")?.focus();
    loadPresets().catch((e) => (failed = ipcOf(e)));
    return () => opener instanceof HTMLElement && opener.focus();
  });
</script>

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && e.preventDefault()}>
  <div
    class="dialog"
    role="dialog"
    tabindex="-1"
    aria-modal="true"
    aria-labelledby="export-title"
    {onkeydown}
  >
    <header>
      <h2 id="export-title">{t("common.dialog.export.title")}</h2>
      <span>{t("common.export.dialog.n_images", { count: imageIds.length })}</span>
    </header>

    <div class="fields">
      <label for="export.preset.manage">{tTool("export.preset.manage", "label")}</label>
      <span class="row">
        <select
          id="export.preset.manage"
          value={preset?.id ?? ""}
          use:help={preset?.builtin ? (`export.preset.${preset.id}` as ToolKey) : "export.preset.manage"}
          onchange={(e) => choosePreset(e.currentTarget.value)}
        >
          <option value="">{t("common.export.dialog.preset_none")}</option>
          {#each presets as p (p.id)}<option value={p.id}>{p.nameKey ? t(p.nameKey) : p.id}</option>{/each}
        </select>
        {#if preset && !preset.builtin}
          <button
            type="button"
            data-delete-preset
            use:help={"export.preset.manage"}
            onclick={() => deletePreset(preset.id)}>{t("common.button.delete")}</button
          >
        {/if}
      </span>
      <label for="export.preset.save">{t("common.export.dialog.preset_name")}</label>
      <span class="row">
        <input id="export.preset.save" maxlength="64" bind:value={presetName} use:help={"export.preset.save"} />
        <button type="button" aria-disabled={!slug} use:help={"export.preset.save"} onclick={savePreset}
          >{t("common.button.save")}</button
        >
      </span>
    </div>

    <fieldset class="fields">
      <legend>{t("common.export.section.format")}</legend>
      <FormatSection bind:settings />
    </fieldset>
    <fieldset class="fields">
      <legend>{t("common.export.section.size")}</legend>
      <SizeSection bind:settings />
    </fieldset>
    <fieldset class="fields">
      <legend>{t("common.export.section.meta")}</legend>
      <MetaSection bind:settings />
    </fieldset>
    <fieldset class="fields">
      <legend>{t("common.export.section.destination")}</legend>
      <DestinationSection bind:settings />
    </fieldset>

    <div class="result" aria-live="polite">
      {#if firstName}<p>{t("common.export.dialog.first_name_preview", { name: firstName })}</p>{/if}
      <p>
        {estimate
          ? t("common.export.dialog.estimate", {
              size: formatBytes(estimate.bytes, intl),
              time: duration(estimate.seconds),
            })
          : t("common.export.dialog.estimate_none")}
      </p>
      {#if lowSpace}
        <p class="problem">
          {t("common.export.disk.low_space_warning", {
            need: formatBytes(lowSpace.needBytes ?? 0, intl),
            free: formatBytes(lowSpace.freeBytes ?? 0, intl),
          })}
        </p>
      {/if}
    </div>
    {#if problem}<p class="problem" role="alert">{message(problem)}</p>{/if}

    <div class="actions">
      <button
        type="button"
        data-start
        aria-disabled={!canStart}
        title={onstart ? undefined : t("common.shell.coming_soon")}
        use:help={{ key: "export.action.start", disabledReasonKey: onstart ? undefined : "common.shell.coming_soon" }}
        onclick={start}>{tTool("export.action.start", "label")}</button
      >
      <button type="button" data-help-key="common.button.cancel" onclick={onclose}>{t("common.button.cancel")}</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.5);
    z-index: 100;
  }
  .dialog {
    width: min(36rem, 100vw);
    max-height: 100vh;
    overflow: auto;
    padding: var(--sp-5);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
  }
  header {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    color: var(--text-secondary);
  }
  h2 {
    margin: 0;
    color: var(--text-primary);
    font-size: var(--fs-xl);
  }
  .fields {
    display: grid;
    grid-template-columns: 12rem minmax(0, 1fr);
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    margin: var(--sp-4) 0 0;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: var(--sp-2);
    font-weight: 600;
  }
  .fields :global(input[type="checkbox"]) {
    justify-self: start;
  }
  .row {
    display: flex;
    gap: var(--sp-2);
  }
  .row > :first-child {
    flex: 1;
    min-width: 0;
  }
  .result {
    margin-top: var(--sp-4);
    overflow-wrap: anywhere;
  }
  .result p {
    margin: var(--sp-1) 0;
  }
  .problem {
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
  }
  [aria-disabled="true"] {
    opacity: 0.5;
  }
</style>
