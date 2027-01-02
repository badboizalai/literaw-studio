<!-- Preset browser of the Edit module (SPEC-L01, contracts/ipc-preset.md). -->
<script module lang="ts">
  // "Skip" hides the strong-preset warning for that session (REQ-U03-33).
  import { SvelteSet } from "svelte/reactivity";

  const skipped = new SvelteSet<string>();
</script>

<script lang="ts">
  import { convertFileSrc, invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import type { Component } from "svelte";
  import { untrack } from "svelte";
  import { help } from "../help/help.action";
  import { has, locale, t, tTool } from "../i18n";
  import {
    commands,
    events,
    type BatchImportResult_Serialize,
    type ContextSummary,
    type DuplicatePolicy,
    type ImportReport_Serialize,
    type PresetAmountState_Serialize,
    type PresetGroup,
    type PresetSummary_Serialize,
  } from "../ipc/bindings";
  import { LiteRawError, normalizeError, throttleLatest, unwrap } from "../ipc/client";
  import { dialogs } from "../shell/hosts/DialogHost.svelte";
  import { showIpcError } from "../shell/hosts/showIpcError";
  import { toasts } from "../shell/hosts/ToastHost.svelte";
  import ContextSelector from "../context/ContextSelector.svelte";
  import { importXmpBatch, PACK_FILE, PRESET_FILE, presetDropZone, XMP_FILE } from "./drop";
  import { defaultGroups } from "./groups";
  import PresetCard from "./PresetCard.svelte";
  import SavePresetDialog from "./SavePresetDialog.svelte";

  let { store }: { store: { readonly sessionId: string } } = $props();
  const sessionId = $derived(store.sessionId);

  let presets = $state.raw<PresetSummary_Serialize[]>([]);
  let context = $state.raw<ContextSummary>();
  let search = $state("");
  let selectedId = $state<string>();
  let applied = $state.raw<PresetAmountState_Serialize>({ active: false });
  let pending = $state<number>();
  let groups = $state.raw<PresetGroup[]>([]);
  let version = $state(0);
  let saving = $state(false);
  let ReportDialog = $state.raw<Component<{
    report?: ImportReport_Serialize;
    batch?: BatchImportResult_Serialize;
    fileName?: string;
    onclose: () => void;
  }>>();
  let importReport = $state.raw<{
    report?: ImportReport_Serialize;
    batch?: BatchImportResult_Serialize;
    fileName?: string;
  } | null>(null);
  let root: HTMLElement;
  const uid = $props.id();

  // Recommended in profile order, then matching, then the rest; ties keep the L01 order (REQ-L04-12).
  const ordered = $derived.by(() => {
    if (!context) return presets;
    const { id, recommendedPresetIds } = context;
    const rank = (p: PresetSummary_Serialize) => {
      const at = recommendedPresetIds.indexOf(p.id);
      if (at >= 0) return at;
      return recommendedPresetIds.length + (p.context?.includes(id) ? 0 : 1);
    };
    return [...presets].sort((a, b) => rank(a) - rank(b));
  });
  const selected = $derived(ordered.find((p) => p.id === selectedId) ?? ordered[0]);

  const avoided = (p: PresetSummary_Serialize) => !!context && !!p.avoidContext?.includes(context.id);
  function badgesOf(p: PresetSummary_Serialize) {
    const keys: string[] = [];
    if (avoided(p)) keys.push("common.preset.badge.context_avoid");
    else if (context && (p.context?.includes(context.id) || context.recommendedPresetIds.includes(p.id)))
      keys.push("common.preset.badge.context_fit");
    if (p.experimental) keys.push("common.preset.badge.experimental");
    return keys.map((key) => t(key));
  }
  const mine = $derived(!!selected && applied.presetId === selected.id);
  const detached = $derived(mine && !applied.active && !!applied.detachedReason);
  const amount = $derived(pending ?? (mine && applied.active ? applied.amount! : (selected?.amountDefault ?? 0)));
  const strong = $derived(amount > 130 && !skipped.has(sessionId));

  const report = (e: unknown) => showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));

  function nameOf(p: PresetSummary_Serialize) {
    if (p.nameText) return (locale.current === "en" && p.nameText.en) || p.nameText.vi;
    const key = [p.nameKey, `${p.nameKey}.label`].find((k) => k && has(k));
    return key ? t(key) : p.id;
  }

  let listed = 0;
  async function load(text = search) {
    const call = ++listed;
    const list = await unwrap(commands.presetList(null, null, null, null, text.trim() || null, null, null));
    if (call !== listed) return; // a newer search won
    presets = [...list].sort((a, b) => Number(b.favorite) - Number(a.favorite));
  }
  $effect(() => {
    load(search).catch(report);
  });

  // A new preset starts from its own defaults.
  let shownId: string | undefined;
  $effect.pre(() => {
    if (selected?.id === shownId) return;
    shownId = selected?.id;
    pending = undefined;
    groups = untrack(() => (selected ? defaultGroups(selected.groups) : []));
  });

  async function refresh(id: string) {
    const state = await unwrap(commands.presetAmountState(id));
    if (id === sessionId) applied = state;
  }

  $effect(() => {
    const id = sessionId;
    pending = undefined;
    applied = { active: false };
    untrack(() => refresh(id)).catch(report);
    const later = throttleLatest(() => void refresh(id).catch(console.warn));
    const stop = events.devParamsChanged.listen(({ payload }) => {
      if (payload.sessionId !== id) return;
      version = payload.version;
      if (payload.source !== "preset") pending = undefined;
      later();
    });
    stop.catch(console.warn);
    return () => void stop.then((unlisten) => unlisten()).catch(console.warn);
  });

  const sendAmount = throttleLatest((id: string, value: number) => {
    unwrap(commands.presetSetAmount(id, value)).then(
      () => refresh(id).catch(console.warn),
      (e) => {
        report(e);
        pending = undefined;
        void refresh(id).catch(console.warn);
      },
    );
  });

  function setAmount(value: number) {
    if (detached) return;
    pending = Math.min(200, Math.max(0, value));
    if (mine && applied.active) sendAmount(sessionId, pending);
  }

  async function apply() {
    if (!selected || !groups.length) return;
    const id = sessionId;
    const preset = selected;
    try {
      // A detached Amount is stale: start again from the preset's default.
      const value = detached ? preset.amountDefault : amount;
      const { report: found } = await unwrap(commands.presetApply(id, preset.id, value, groups));
      pending = undefined;
      toasts.show({ messageKey: "common.toast.preset_applied", params: { name: nameOf(preset) }, severity: "info" });
      if (context && avoided(preset)) {
        const own = `common.preset.avoid.${preset.id}`;
        const reason = t(has(own) ? own : "common.preset.context_avoid_reason");
        const params = { context: t(context.nameKey), reason };
        toasts.show({ messageKey: "common.preset.context_avoid_message", params, severity: "info" });
      }
      for (const kind of ["skipped", "clamped"] as const) {
        const count = found[kind].length;
        if (count) toasts.show({ messageKey: `common.preset.report.${kind}`, params: { count }, severity: "warning" });
      }
      await refresh(id);
    } catch (e) {
      report(e);
    }
  }

  // Hover preview changes nothing; without a decoded image the core refuses, which is not worth a message.
  let previewing: string | undefined;
  function preview(p: PresetSummary_Serialize) {
    previewing = sessionId;
    unwrap(commands.presetPreview(sessionId, p.id, p.amountDefault, null)).catch(console.warn);
  }
  function endPreview() {
    if (!previewing) return;
    unwrap(commands.presetPreviewEnd(previewing)).catch(console.warn);
    previewing = undefined;
  }
  $effect(() => endPreview);

  async function favorite() {
    if (!selected) return;
    await unwrap(commands.presetFavorite(selected.id, !selected.favorite)).then(() => load()).catch(report);
  }

  async function uninstall() {
    const packId = selected?.packId;
    if (!packId) return;
    const ok = await dialogs.confirm({
      titleKey: "preset.pack.uninstall.label",
      bodyKey: "preset.pack.uninstall.tooltip_short",
      primaryKey: "common.button.delete",
      cancelKey: "common.button.cancel",
      danger: true,
    });
    if (ok) await unwrap(commands.presetUninstallPack(packId)).then(() => load()).catch(report);
  }

  async function install(path: string) {
    try {
      let result = await unwrap(commands.presetImportPack(path, false));
      if (result.status === "needs_confirmation") {
        const ok = await dialogs.confirm({
          titleKey: "preset.pack.install.label",
          bodyKey: "common.preset.pack_confirm_unverified",
          params: { name: result.packId },
          primaryKey: "common.button.ok",
          cancelKey: "common.button.cancel",
          danger: true,
        });
        if (!ok) return;
        result = await unwrap(commands.presetImportPack(path, true));
      }
      await load();
    } catch (e) {
      report(e);
    }
  }

  async function showImportReport(data: {
    report?: ImportReport_Serialize;
    batch?: BatchImportResult_Serialize;
    fileName?: string;
  }) {
    if (!ReportDialog) {
      const mod = await import("./ImportReportDialog.svelte");
      ReportDialog = mod.default;
    }
    importReport = data;
  }

  async function askDuplicatePolicy(): Promise<DuplicatePolicy> {
    const replace = await dialogs.confirm({
      titleKey: "common.xmp_import.report.duplicate_title",
      bodyKey: "common.xmp_import.report.duplicate_body",
      primaryKey: "common.xmp_import.report.replace",
      cancelKey: "common.xmp_import.report.keep_both",
    });
    return replace ? "replace" : "keep_both";
  }

  function baseName(path: string) {
    return path.split(/[\\/]/).pop() ?? path;
  }

  async function importSingleXmp(path: string) {
    try {
      let res = await unwrap(commands.presetImportXmp(path, "ask"));
      if (res.status === "duplicate") {
        const policy = await askDuplicatePolicy();
        res = await unwrap(commands.presetImportXmp(path, policy));
      }
      await load();
      await showImportReport({ report: res.report, fileName: baseName(path) });
    } catch (e) {
      report(e);
    }
  }

  async function importBatchXmp(paths: string[]) {
    try {
      const policy = await askDuplicatePolicy();
      const result = await importXmpBatch(paths, policy, () => {}, () => {});
      await load();
      await showImportReport({ batch: result });
    } catch (e) {
      report(e);
    }
  }

  async function dispatchPaths(paths: string[], isDirectory = false) {
    if (!paths.length) return;
    if (isDirectory) {
      await importBatchXmp(paths);
      return;
    }
    const packs = paths.filter((p) => PACK_FILE.test(p));
    const jsonPresets = paths.filter((p) => PRESET_FILE.test(p));
    const xmps = paths.filter((p) => XMP_FILE.test(p));
    for (const p of packs) await install(p);
    for (const p of jsonPresets) {
      try {
        await unwrap(commands.presetImportFile(p));
        await load();
      } catch (e) {
        report(e);
      }
    }
    if (xmps.length === 1) await importSingleXmp(xmps[0]);
    else if (xmps.length > 1) await importBatchXmp(xmps);
  }

  async function pickImportFiles() {
    try {
      const picked = await invoke<string | string[] | null>("plugin:dialog|open", {
        options: { multiple: true, directory: false },
      });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      await dispatchPaths(paths, false);
    } catch (e) {
      report(e);
    }
  }

  async function pickImportFolder() {
    try {
      const picked = await invoke<string | string[] | null>("plugin:dialog|open", {
        options: { multiple: false, directory: true },
      });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      await dispatchPaths(paths, true);
    } catch (e) {
      report(e);
    }
  }

  // Tauri delivers file drops as this event, with paths; the DOM never sees them.
  $effect(() => {
    const stop = listen<{ paths: string[]; position: { x: number; y: number } }>("tauri://drag-drop", ({ payload }) => {
      if (presetDropZone(payload) !== root) return;
      void dispatchPaths(payload.paths, false);
    });
    stop.catch(console.warn);
    return () => void stop.then((unlisten) => unlisten()).catch(console.warn);
  });

  const optionId = (p: PresetSummary_Serialize) => `${uid}-${p.id}`;
  const thumb = (p: PresetSummary_Serialize) =>
    `${convertFileSrc("preset-thumb", "literaw")}/${sessionId}/${p.id}?a=${p.amountDefault}&v=${version}-${p.hash.slice(0, 8)}`;

  function onkeydown(event: KeyboardEvent) {
    if (!selected || event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.shiftKey) {
      const step = { ArrowUp: 5, ArrowRight: 5, ArrowDown: -5, ArrowLeft: -5 }[event.key];
      if (!step) return;
      event.preventDefault();
      setAmount(amount + step);
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      void apply();
      return;
    }
    const at = ordered.indexOf(selected);
    const next = { ArrowUp: at - 1, ArrowDown: at + 1, Home: 0, End: ordered.length - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    const target = ordered[Math.min(ordered.length - 1, Math.max(0, next))];
    selectedId = target.id;
    document.getElementById(optionId(target))?.scrollIntoView?.({ block: "nearest" });
  }

  function openGuide() {
    const sourceKey = "preset.card.amount";
    const detail = { anchor: tTool(sourceKey, "guide_anchor"), sourceKey };
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail }));
  }

  function skip() {
    skipped.add(sessionId);
  }
</script>

<div bind:this={root} class="presets" data-drop="preset">
  {#if strong}
    <div class="banner" role="status">
      <span aria-hidden="true">⚠</span>
      <span>{t("common.warning.preset_strong")}</span>
      <button type="button" data-help-key="common.button.learn_more" onclick={openGuide}>{t("common.button.learn_more")}</button>
      <button type="button" data-help-key="common.button.skip" onclick={skip}>{t("common.button.skip")}</button>
    </div>
  {/if}
  <ContextSelector {sessionId} revision={presets} bind:current={context} />
  <label>
    {tTool("preset.browser.search", "label")}
    <input type="search" bind:value={search} data-help-key="preset.browser.search" use:help={"preset.browser.search"} />
  </label>
  <button type="button" data-help-key="preset.save.name" use:help={"preset.save.name"} onclick={() => (saving = true)}>
    {t("common.button.save")}
  </button>
  <button type="button" data-help-key="preset.import.xmp" use:help={"preset.import.xmp"} onclick={() => void pickImportFiles()}>
    {tTool("preset.import.xmp", "label")}
  </button>
  <button type="button" data-help-key="preset.import.xmp" use:help={"preset.import.xmp"} onclick={() => void pickImportFolder()}>
    {t("common.xmp_import.report.folder")}
  </button>
  <p>{tTool("preset.pack.install", "tooltip_short")}</p>
  {#if presets.length}
    <ul
      role="listbox"
      tabindex="0"
      aria-label={t("common.menu.preset")}
      aria-activedescendant={selected && optionId(selected)}
      data-help-key="preset.card.apply"
      use:help={"preset.card.apply"}
      {onkeydown}
      onpointerleave={endPreview}
    >
      {#each ordered as p (p.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events (the listbox handles the keys) -->
        <li
          role="option"
          id={optionId(p)}
          aria-selected={p.id === selected?.id}
          onclick={() => (selectedId = p.id)}
          ondblclick={() => void apply()}
          onpointerenter={() => preview(p)}
        >
          <img src={thumb(p)} alt="" loading="lazy" width="48" height="48" />
          <span data-name>{nameOf(p)}</span>
          {#each badgesOf(p) as badge (badge)}
            <span class="badge">{badge}</span>
          {/each}
        </li>
      {/each}
    </ul>
  {:else}
    <p>{t(search.trim() ? "common.empty.search.title" : "common.empty.presets.title")}</p>
  {/if}
  {#if selected}
    <PresetCard
      preset={selected}
      name={nameOf(selected)}
      {amount}
      {detached}
      badges={badgesOf(selected)}
      bind:groups
      onamount={setAmount}
      onapply={apply}
      onfavorite={favorite}
      onuninstall={uninstall}
    />
  {/if}
</div>
{#if saving}
  <SavePresetDialog {sessionId} onsaved={() => void load().catch(report)} onclose={() => (saving = false)} />
{/if}
{#if importReport && ReportDialog}
  <ReportDialog
    report={importReport.report}
    batch={importReport.batch}
    fileName={importReport.fileName}
    onclose={() => (importReport = null)}
  />
{/if}

<style>
  .presets {
    display: grid;
    gap: var(--sp-2);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 40vh;
    overflow: auto;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    cursor: pointer;
    flex-wrap: wrap;
    overflow-wrap: anywhere;
  }
  .badge {
    padding: 0 var(--sp-1);
    border: 1px solid var(--accent);
    border-radius: var(--r-md);
    font-size: 0.85em;
  }
  img {
    object-fit: cover;
  }
  li[aria-selected="true"] {
    background: var(--bg-elevated);
    outline: 1px solid var(--accent);
  }
  .banner {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    padding: var(--sp-2);
    border: 1px solid var(--warning);
    border-radius: var(--r-md);
  }
</style>
