<script lang="ts">
  import { onMount, type Component } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import ExportDialog from "../export/ExportDialog.svelte";
  import { locale, setLocale, t, tTool } from "../i18n";
  import { commands } from "../ipc/bindings";
  import { unwrap } from "../ipc/client";
  import ToastHost from "./hosts/ToastHost.svelte";
  import { watchOpenPaths } from "./openPaths";
  import type { ModuleId } from "./registry/panels";
  import { createShortcutRegistry, DEFAULT_SHORTCUTS, isTextInput, type ShortcutAction } from "./registry/shortcuts";
  import TopBar from "./TopBar.svelte";

  let shell: HTMLDivElement;

  const MODULES: readonly ModuleId[] = ["library", "edit", "retouch", "effects", "export"];
  // REQ-U01-03: a module mounts on first visit and then stays in the DOM.
  let active = $state<ModuleId>("library");
  const visited = new SvelteSet<ModuleId>(["library"]);
  function select(module: ModuleId) {
    visited.add(module);
    active = module;
  }

  onMount(() => watchOpenPaths(select));

  // shortcut: exports the open images; use the library selection once it exists (SPEC-U02).
  let exporting = $state.raw<string[] | null>(null);
  async function openExport() {
    const state = await unwrap(commands.appGetState()).catch(console.warn);
    exporting = [...new Set(state?.openSessions.map((s) => s.imageId))];
  }

  // REQ-U09-26: the page is a lazy chunk, fetched on first open.
  let SettingsPage = $state.raw<Component<{ onclose: () => void }> | null>(null);
  let settingsOpen = $state(false);
  async function openSettings() {
    SettingsPage ??= (await import("../settings/SettingsPage.svelte")).default;
    settingsOpen = true;
  }

  const action = (actionId: string, run: () => unknown): ShortcutAction => ({
    ...DEFAULT_SHORTCUTS.find((a) => a.actionId === actionId)!,
    run: () => void run(),
  });
  const actions = [
    ...MODULES.map((m) => action(`shell.module_${m}`, () => select(m))),
    action("file.export", openExport),
    action("settings.open", openSettings),
    action("shell.switch_language", () => setLocale(locale.current === "vi" ? "en" : "vi")),
  ];
  const registry = createShortcutRegistry((toolKey) => t(`${toolKey}.label`));
  actions.forEach((a) => registry.register(a));

  function openGuide() {
    const sourceKey = "common.shell.help";
    const detail = { anchor: tTool(sourceKey, "guide_anchor"), sourceKey };
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail }));
  }
  // Menu only: F1 belongs to the help system, so it is not registered with the dispatcher.
  const menuActions = [...actions, action("shell.guide", openGuide)];

  function onkeydown(event: KeyboardEvent) {
    cycleRegion(event);
    registry.dispatch(event, {
      module: active,
      inTextInput: isTextInput(document.activeElement),
      composing: event.isComposing,
    });
  }

  // REQ-U01-22: F6 / Shift+F6 cycle the regions, wrapping.
  function cycleRegion(event: KeyboardEvent) {
    if (event.key !== "F6" || event.ctrlKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    const regions = [...shell.querySelectorAll<HTMLElement>("[data-region]")];
    const at = regions.findIndex((r) => r.contains(document.activeElement));
    const step = event.shiftKey ? -1 : 1;
    const next = at < 0 ? (event.shiftKey ? -1 : 0) : at + step;
    regions.at(next % regions.length)?.focus();
  }
</script>

<svelte:window onkeydown={onkeydown} />

<div class="shell" bind:this={shell}>
  <header data-region="top" tabindex="-1" aria-label={t("common.shell.region.top")}>
    <TopBar modules={MODULES} {active} {visited} actions={menuActions} onselect={select} onguide={openGuide} onsettings={openSettings} />
  </header>
  <aside data-region="left" tabindex="-1" aria-label={t("common.shell.region.left")}></aside>
  <main data-region="main" tabindex="-1" aria-label={t("common.shell.region.main")}>
    {#each [...visited] as module (module)}
      <div
        class="module"
        role="tabpanel"
        id="module-{module}"
        aria-labelledby="tab-{module}"
        data-module={module}
        hidden={module !== active}
        inert={module !== active}
      ></div>
    {/each}
  </main>
  <aside data-region="right" tabindex="-1" aria-label={t("common.shell.region.right")}></aside>
  <nav data-region="filmstrip" tabindex="-1" aria-label={t("common.shell.region.filmstrip")}></nav>
  <footer data-region="status" tabindex="-1" aria-label={t("common.shell.region.status")}></footer>
</div>
<ToastHost />
{#if settingsOpen && SettingsPage}<SettingsPage onclose={() => (settingsOpen = false)} />{/if}
{#if exporting}<ExportDialog imageIds={exporting} onclose={() => (exporting = null)} />{/if}

<style>
  /* index.html's skeleton repeats these tracks */
  .shell {
    display: grid;
    grid-template:
      "top top top" 3rem
      "left main right" minmax(0, 1fr)
      "filmstrip filmstrip filmstrip" 6rem
      "status status status" 1.5rem
      / 280px minmax(0, 1fr) 320px;
    height: 100vh;
  }
  [data-region] {
    background: var(--bg-panel);
    overflow: auto;
  }
  header[data-region] {
    overflow: visible; /* menus drop below the bar */
  }
  .module {
    position: absolute;
    inset: 0;
    overflow: auto;
  }
  /* display:none would drop scroll positions; visibility keeps them (REQ-U01-03). */
  .module[hidden] {
    display: block;
    visibility: hidden;
  }
  [data-region]:focus {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  header {
    grid-area: top;
    border-bottom: 1px solid var(--border);
  }
  aside[data-region="left"] {
    grid-area: left;
    border-right: 1px solid var(--border);
  }
  main {
    grid-area: main;
    position: relative;
    background: var(--bg-canvas-dark);
  }
  aside[data-region="right"] {
    grid-area: right;
    border-left: 1px solid var(--border);
  }
  nav {
    grid-area: filmstrip;
    border-top: 1px solid var(--border);
  }
  footer {
    grid-area: status;
    border-top: 1px solid var(--border);
  }
</style>
