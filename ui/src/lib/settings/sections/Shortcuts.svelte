<script lang="ts">
  import { SvelteMap } from "svelte/reactivity";
  import { help } from "../../help/help.action";
  import { effectiveShortcuts } from "../../help/HelpTipBody.svelte";
  import { locale, t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import type { ShortcutPreset } from "../../ipc/bindings";
  import { LiteRawError } from "../../ipc/client";
  import { dialogs } from "../../shell/hosts/DialogHost.svelte";
  import { keyParts } from "../../shell/ModuleTabs.svelte";
  import { createShortcutRegistry, DEFAULT_SHORTCUTS, type ShortcutAction } from "../../shell/registry/shortcuts";
  import { fold } from "../../text/fold";
  import { settings, setSettings } from "../store.svelte";
  import { exportShortcuts, importShortcuts, SHORTCUTS_FILE_EXT } from "../shortcuts/io";
  import KeyCapture from "../shortcuts/KeyCapture.svelte";
  import {
    assignShortcut,
    removeShortcutCombo,
    resetAllShortcuts,
    resetShortcut,
    setPreset,
    syncShortcuts,
    takenDefaultActions,
    type KeyCombo,
    type ShortcutConfig,
    type ShortcutRegistry,
  } from "../shortcuts/overrides";

  interface Props {
    registry?: ShortcutRegistry;
  }
  let { registry: injected }: Props = $props();

  const fallbackRegistry = () => {
    const reg = createShortcutRegistry((toolKey) => tTool(toolKey as ToolKey, "label"));
    for (const spec of DEFAULT_SHORTCUTS) reg.register({ ...spec, run: () => {} });
    return reg;
  };

  const registry = $derived(injected ?? effectiveShortcuts.registry ?? fallbackRegistry());

  const PRESETS: readonly ShortcutPreset[] = ["literaw", "lightroom"];
  let query = $state("");
  let version = $state(0);
  let capturing = $state<{ actionId: string; mode: "set" | "add" } | null>(null);
  let status = $state<string>();
  let error = $state<string>();
  let fileInput: HTMLInputElement;

  const config = $derived<ShortcutConfig>({
    preset: settings.value?.shortcuts?.preset ?? "literaw",
    overrides: settings.value?.shortcuts?.overrides ?? {},
  });

  $effect(() => {
    const reg = registry;
    const stop = reg.onChange(() => {
      version += 1;
    });
    return stop;
  });

  const formatCombo = (combo: KeyCombo) =>
    keyParts(combo)
      .join("+")
      .replace("Comma", ",")
      .replace("Slash", "/")
      .replace("Backslash", "\\");

  function actionLabel(action: ShortcutAction): string {
    // Reading locale.current ensures labels update when language changes.
    void locale.current;
    const label = tTool(action.toolKey as ToolKey, "label");
    return label.includes("⟦") ? action.actionId : label;
  }

  const actions = $derived.by(() => {
    void version;
    return registry.listActions();
  });

  const takenIds = $derived.by(() => {
    void version;
    return new Set(takenDefaultActions(registry, config));
  });

  const groups = $derived.by(() => {
    void locale.current;
    const needle = fold(query.trim());
    const filtered = actions.filter((action) => {
      if (!needle) return true;
      const haystack = fold(`${actionLabel(action)} ${action.actionId} ${action.keys.map(formatCombo).join(" ")}`);
      return haystack.includes(needle);
    });
    const byScope = new SvelteMap<string, ShortcutAction[]>();
    for (const row of filtered) {
      byScope.set(row.scope, [...(byScope.get(row.scope) ?? []), row]);
    }
    return [...byScope].map(([scope, items]) => ({
      scope,
      title:
        scope === "global"
          ? t("common.shell.shortcuts_sheet.scope_global")
          : tTool(`common.nav.${scope}` as ToolKey, "label"),
      items,
    }));
  });

  async function persist(next: ShortcutConfig) {
    error = undefined;
    try {
      await setSettings({ shortcuts: next });
    } catch (cause) {
      if (!(cause instanceof LiteRawError)) throw cause;
      error = cause.toMessage(t);
    }
  }

  async function onPresetChange(nextPreset: ShortcutPreset) {
    status = undefined;
    const { config: next } = setPreset(registry, config, nextPreset);
    await persist(next);
  }

  async function onCapture(actionId: string, mode: "set" | "add", combo: KeyCombo) {
    status = undefined;
    error = undefined;
    const res = assignShortcut(registry, config, actionId, combo, { mode });
    if (res.ok) {
      capturing = null;
      await persist(res.config);
      return;
    }
    if (res.reason === "reserved") {
      error = t("common.settings.shortcuts.reserved");
      return;
    }
    if (res.reason === "conflict") {
      capturing = null;
      const names = [
        ...new Set(
          res.conflicts.map((c) => {
            const otherId = c.a === actionId ? c.b : c.a;
            const other = actions.find((a) => a.actionId === otherId);
            return other ? actionLabel(other) : otherId;
          }),
        ),
      ].join(", ");

      const confirmed = await dialogs.confirm({
        titleKey: "common.settings.shortcuts.conflict_title",
        bodyKey: "common.settings.shortcuts.conflict_body",
        params: { combo: formatCombo(combo), action: names },
        primaryKey: "common.settings.shortcuts.replace",
        cancelKey: "common.button.cancel",
        danger: true,
      });
      if (!confirmed) return;

      const replaced = assignShortcut(registry, config, actionId, combo, { mode, replace: true });
      if (replaced.ok) await persist(replaced.config);
    }
  }

  async function onRemoveCombo(actionId: string, combo: KeyCombo) {
    status = undefined;
    const next = removeShortcutCombo(registry, config, actionId, combo);
    await persist(next);
  }

  async function onResetOne(actionId: string) {
    status = undefined;
    const { config: next } = resetShortcut(registry, config, actionId);
    await persist(next);
  }

  async function onResetAll() {
    status = undefined;
    const confirmed = await dialogs.confirm({
      titleKey: "common.settings.section.shortcuts",
      bodyKey: "common.settings.shortcuts.reset_all_confirm",
      primaryKey: "common.settings.shortcuts.reset_all.label",
      cancelKey: "common.button.cancel",
      danger: true,
    });
    if (!confirmed) return;
    const next = resetAllShortcuts(registry);
    await persist(next);
  }

  function onExport() {
    status = undefined;
    error = undefined;
    const json = exportShortcuts(config);
    const blob = new Blob([json], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = `literaw${SHORTCUTS_FILE_EXT}`;
    link.click();
    URL.revokeObjectURL(url);
  }

  async function onImportFile(event: Event & { currentTarget: HTMLInputElement }) {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = "";
    if (!file) return;
    status = undefined;
    error = undefined;

    const raw = await file.text();
    const res = importShortcuts(raw, registry);
    if (!res.ok) {
      if (res.reason === "conflict") {
        const details = res.conflicts.map((c) => `${formatCombo(c.combo)} (${c.a} / ${c.b})`).join(", ");
        error = t("common.settings.shortcuts.import_conflict", { details });
      } else if (res.reason === "reserved") {
        error = t("common.settings.shortcuts.import_reserved");
      } else {
        error = t("common.settings.shortcuts.import_invalid");
      }
      return;
    }

    syncShortcuts(registry, res.config);
    await persist(res.config);
    status =
      res.unknownActions.length > 0
        ? t("common.settings.shortcuts.import_report", {
            count: res.unknownActions.length,
            actions: res.unknownActions.join(", "),
          })
        : t("common.settings.shortcuts.import_ok");
  }
</script>

<div class="shortcuts-section">
  <div class="toolbar">
    <label>
      {tTool("common.settings.shortcuts.preset", "label")}
      <select
        value={config.preset}
        disabled={!settings.value}
        data-help-key="common.settings.shortcuts.preset"
        {@attach (node) => help(node, "common.settings.shortcuts.preset").destroy}
        onchange={({ currentTarget }) => onPresetChange(currentTarget.value as ShortcutPreset)}
      >
        {#each PRESETS as preset (preset)}
          <option value={preset}>{t(`common.settings.shortcuts_preset.${preset}`)}</option>
        {/each}
      </select>
    </label>

    <input
      type="search"
      bind:value={query}
      aria-label={t("common.settings.shortcuts.search_placeholder")}
      placeholder={t("common.settings.shortcuts.search_placeholder")}
      data-help-key="common.settings.search"
      {@attach (node) => help(node, "common.settings.search").destroy}
    />

    <div class="actions">
      <button
        type="button"
        disabled={!settings.value}
        data-help-key="common.settings.shortcuts.import"
        {@attach (node) => help(node, "common.settings.shortcuts.import").destroy}
        onclick={() => fileInput.click()}>{tTool("common.settings.shortcuts.import", "label")}</button
      >
      <input
        bind:this={fileInput}
        type="file"
        accept="{SHORTCUTS_FILE_EXT},.json"
        data-help-key="common.settings.shortcuts.import"
        hidden
        onchange={onImportFile}
      />
      <button
        type="button"
        disabled={!settings.value}
        data-help-key="common.settings.shortcuts.export"
        {@attach (node) => help(node, "common.settings.shortcuts.export").destroy}
        onclick={onExport}>{tTool("common.settings.shortcuts.export", "label")}</button
      >
      <button
        type="button"
        disabled={!settings.value}
        data-help-key="common.settings.shortcuts.reset_all"
        {@attach (node) => help(node, "common.settings.shortcuts.reset_all").destroy}
        onclick={onResetAll}>{tTool("common.settings.shortcuts.reset_all", "label")}</button
      >
    </div>
  </div>

  {#if status}<p role="status">{status}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if groups.length === 0}
    <p role="status">{t("common.settings.shortcuts.search_empty")}</p>
  {:else}
    {#each groups as group (group.scope)}
      <section class="group">
        <h4>{group.title}</h4>
        <ul>
          {#each group.items as action (action.actionId)}
            <li data-action={action.actionId}>
              <div class="meta">
                <span class="label">{actionLabel(action)}</span>
                {#if takenIds.has(action.actionId)}
                  <small class="note">{t("common.settings.shortcuts.default_key_taken")}</small>
                {/if}
              </div>

              <div class="bindings">
                {#if capturing?.actionId === action.actionId}
                  <KeyCapture
                    oncapture={(combo) => onCapture(action.actionId, capturing!.mode, combo)}
                    oncancel={() => (capturing = null)}
                  />
                {:else}
                  <div class="keys">
                    {#if action.keys.length === 0}
                      <span class="muted">{t("common.settings.shortcuts.unassigned")}</span>
                    {:else}
                      {#each action.keys as combo (combo)}
                        <span class="badge">
                          <kbd>{formatCombo(combo)}</kbd>
                          <button
                            type="button"
                            aria-label={t("common.settings.shortcuts.remove_combo", { combo: formatCombo(combo) })}
                            data-help-key="common.settings.shortcuts.assign"
                            {@attach (node) => help(node, "common.settings.shortcuts.assign").destroy}
                            onclick={() => onRemoveCombo(action.actionId, combo)}>×</button
                          >
                        </span>
                      {/each}
                    {/if}
                  </div>
                  <div class="row-actions">
                    <button
                      type="button"
                      disabled={!settings.value}
                      data-help-key="common.settings.shortcuts.assign"
                      {@attach (node) => help(node, "common.settings.shortcuts.assign").destroy}
                      onclick={() => (capturing = { actionId: action.actionId, mode: "set" })}
                      >{tTool("common.settings.shortcuts.assign", "label")}</button
                    >
                    <button
                      type="button"
                      disabled={!settings.value}
                      data-help-key="common.settings.shortcuts.assign"
                      {@attach (node) => help(node, "common.settings.shortcuts.assign").destroy}
                      onclick={() => (capturing = { actionId: action.actionId, mode: "add" })}
                      >{t("common.settings.shortcuts.add_combo")}</button
                    >
                    <button
                      type="button"
                      disabled={!settings.value || !Object.hasOwn(config.overrides, action.actionId)}
                      data-help-key="common.settings.shortcuts.reset_one"
                      {@attach (node) => help(node, "common.settings.shortcuts.reset_one").destroy}
                      onclick={() => onResetOne(action.actionId)}
                      >{tTool("common.settings.shortcuts.reset_one", "label")}</button
                    >
                  </div>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  {/if}
</div>

<style>
  .shortcuts-section {
    display: grid;
    gap: var(--sp-4);
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--sp-3);
  }
  label {
    display: grid;
    gap: var(--sp-1);
    min-width: 0;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-left: auto;
  }
  .group h4 {
    margin: 0 0 var(--sp-2);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--border);
  }
  .meta {
    display: grid;
    gap: 2px;
    min-width: 10rem;
  }
  .note, .muted {
    font-size: 0.875em;
    opacity: 0.8;
  }
  .bindings {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .keys, .row-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1);
  }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }
  .error {
    margin: 0;
    color: var(--danger);
  }
  select, input, button {
    font: inherit;
    max-width: 100%;
  }
</style>
