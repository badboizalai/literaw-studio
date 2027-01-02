<script lang="ts">
  import { onDestroy, onMount, tick, untrack, type Component } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import AutoSyncToggle from "../batch/AutoSyncToggle.svelte";
  import { createAutoSyncStore } from "../batch/store.svelte";
  import { ParamCommitter } from "../develop/params/commit";
  import { DevelopParamStore } from "../develop/params/paramStore.svelte";
  import { autoTone, registerDevelopPanels, resetAll } from "../develop/panels/register";
  import type { TrySession } from "../guide/tryResolver";
  import LibraryPage from "../../routes/library/+page.svelte";
  import GuideDrawerHost from "../guide/GuideDrawerHost.svelte";
  import { helpController } from "../help/help.action";
  import { bindShortcutRegistry } from "../help/HelpTipBody.svelte";
  import { locale, setLocale, t, tTool } from "../i18n";
  import Filmstrip from "../library/Filmstrip.svelte";
  import { commands, events, type PanelsSettings_Serialize } from "../ipc/bindings";
  import { LiteRawError, unwrap } from "../ipc/client";
  import { bootOnboarding, bootCoachMarks, type BannerProps, type OnboardingController, type OnboardingMode, type WizardProps } from "../onboarding";
  import type { ActiveCoach } from "../onboarding/coach/coachmarks";
  import { registerPresetPanel } from "../preset/register";
  import { settings, setSettings } from "../settings/store.svelte";
  import FilmstripSlot from "./FilmstripSlot.svelte";
  import SidePanel from "./SidePanel.svelte";
  import DialogHost from "./hosts/DialogHost.svelte";
  import ShortcutSheet from "./hosts/ShortcutSheet.svelte";
  import ToastHost, { toasts } from "./hosts/ToastHost.svelte";
  import { createUndoRouter, registerUndoActions } from "./actions/undo";
  import { showIpcError } from "./hosts/showIpcError";
  import { watchOpenPaths } from "./openPaths";
  import { createPanelRegistry, type ModuleId, type PanelRegistry } from "./registry/panels";
  import { createShortcutRegistry, DEFAULT_SHORTCUTS, isTextInput, type ShortcutAction } from "./registry/shortcuts";
  import TopBar from "./TopBar.svelte";

  let { panelRegistry }: { panelRegistry?: PanelRegistry } = $props();
  const developRegistry = createPanelRegistry();
  registerDevelopPanels(developRegistry);
  registerPresetPanel(developRegistry);
  developRegistry.register({ id: "edit.mask", module: "edit", region: "right", minLevel: "basic", order: 10,
    toolKey: "edit.mask.brush", paramPaths: ["/masks"], component: () => import("../develop/mask/MaskPanel.svelte") });
  developRegistry.register({ id: "retouch.heal", module: "retouch", region: "right", minLevel: "basic", order: 0,
    toolKey: "retouch.heal.spot", paramPaths: ["/heal"], component: () => import("../panels/retouch/heal/HealPanel.svelte") });
  developRegistry.register({ id: "retouch.skin", module: "retouch", region: "right", minLevel: "basic", order: 1,
    toolKey: "retouch.skin.panel", paramPaths: ["/retouch/layers"], component: () => import("../panels/retouch/SkinPanel.svelte") });
  const guidePanels = $derived(panelRegistry ?? developRegistry);
  let develop = $state.raw<{ store: DevelopParamStore; catalog: TrySession["catalog"]; committer: ParamCommitter }>();

  $effect(() => {
    const store = develop?.store;
    if (!store) return;
    let cancelled = false;
    let disconnect: (() => void) | undefined;
    void store.connect().then((stop) => {
      if (cancelled) stop();
      else disconnect = stop;
    }).catch(console.warn);
    return () => {
      cancelled = true;
      disconnect?.();
    };
  });

  function failChunk(error: unknown) {
    console.warn(error);
    toasts.show({ messageKey: "common.error.unknown", severity: "error" });
  }

  function tryDevelop({ id, catalog }: TrySession) {
    if (develop?.store.sessionId !== id) {
      const store = new DevelopParamStore(id, catalog);
      develop = { store, catalog, committer: new ParamCommitter(store) };
    }
    if (panels.right_collapsed) setPanels({ right_collapsed: false });
    select("edit");
  }

  let shell: HTMLDivElement;
  let guideSpace = $state(0);

  const MODULES: readonly ModuleId[] = ["library", "edit", "retouch", "effects", "export"];
  // REQ-U01-03: a module mounts on first visit and then stays in the DOM.
  let active = $state<ModuleId>("library");
  const visited = new SvelteSet<ModuleId>(["library"]);
  let DevelopWorkspace = $state.raw<typeof import("../develop/canvas/DevelopWorkspace.svelte").default>();
  let DevelopWarningBanner = $state.raw<typeof import("../develop/WarningBanner.svelte").default>();
  let canvasModule = $state.raw<typeof import("../canvas/ImageCanvas.svelte")>();
  let developRequest = $state.raw<{ imageId: string }>();
  let zoom = $state<number>();
  let ShellOverlays = $state.raw<typeof import("./hosts/ShellOverlays.svelte").default>();
  let StatusFooter = $state.raw<typeof import("./hosts/StatusFooter.svelte").default>();
  let ModeSwitch = $state.raw<typeof import("./ModeSwitch.svelte").default>();
  let shellStore = $state.raw<import("./stores/shell.svelte").ShellStore>();
  let modeLoading = false;
  let QueueView = $state.raw<typeof import("../batch/queue/QueueView.svelte").default>();
  let ResumePrompt = $state.raw<typeof import("../batch/queue/ResumePrompt.svelte").default>();

  const developing = (module: ModuleId) => module === "edit" || module === "retouch";

  function openDevelop(imageId: string) {
    developRequest = { imageId };
    select("edit");
  }

  function select(module: ModuleId) {
    if (developing(module) && !DevelopWorkspace) {
      void Promise.all([
        import("../develop/canvas/DevelopWorkspace.svelte"),
        import("../canvas/ImageCanvas.svelte"),
      ])
        .then(([workspace, canvas]) => {
          canvasModule = canvas;
          DevelopWorkspace = workspace.default;
          void import("../develop/WarningBanner.svelte")
            .then((banner) => { DevelopWarningBanner = banner.default; })
            .catch(failChunk);
        })
        .catch(failChunk);
    }
    if (module === "export" && !QueueView) {
      void import("../batch/queue/QueueView.svelte").then((m) => { QueueView = m.default; }).catch(failChunk);
    }
    if (module !== "library" && !ModeSwitch && !modeLoading) {
      modeLoading = true;
      void Promise.all([import("./ModeSwitch.svelte"), import("./stores/shell.svelte")])
        .then(([modeMod, storeMod]) => {
          const store = new storeMod.ShellStore(guidePanels, {
            ...storeMod.ipcShellDeps,
            save: (ui) => setSettings({ ui }),
          });
          const savedLevel = settings.value?.ui?.level;
          if (savedLevel === "oneclick" || savedLevel === "basic" || savedLevel === "advanced") store.level = savedLevel;
          store.module = active;
          shellStore = store;
          ModeSwitch = modeMod.default;
        })
        .catch(failChunk)
        .finally(() => { modeLoading = false; });
    }
    if (module === "retouch") visited.add("edit"); // Retouch shows the Develop canvas
    visited.add(module);
    active = module;
    if (shellStore) shellStore.module = module;
    void tick().then(() => {
      if (active === module) coaches?.showModule();
    });
  }

  $effect(() => {
    const store = shellStore;
    if (!store) return;
    const saved = settings.value?.ui?.level;
    if (saved === "oneclick" || saved === "basic" || saved === "advanced") store.level = saved;
  });

  $effect(() => {
    const store = shellStore;
    const sessionId = develop?.store.sessionId ?? null;
    if (!store) return;
    let cancelled = false;
    let stop: (() => void) | undefined;
    void store.watchParams(sessionId).then((unlisten) => {
      if (cancelled) unlisten();
      else stop = unlisten;
    }).catch(console.warn);
    return () => {
      cancelled = true;
      stop?.();
    };
  });

  // Lazy onboarding (REQ-U07-01, -02, -25): wizard/banner chunks load only when needed.
  let onboarding: OnboardingController | undefined;
  let obMode = $state<OnboardingMode>("idle");
  let ObWizard = $state.raw<Component<WizardProps> | null>(null);
  let ObBanner = $state.raw<Component<BannerProps> | null>(null);
  let obState = $state.raw<OnboardingController["state"]>(null);
  function syncOnboarding() {
    if (!onboarding) return;
    obMode = onboarding.mode;
    ObWizard = onboarding.Wizard;
    ObBanner = onboarding.Banner;
    obState = onboarding.state;
  }

  let coaches: ReturnType<typeof bootCoachMarks> | undefined;
  let Coach = $state.raw<typeof import("../onboarding/coach/CoachMark.svelte").default>();
  let coach = $state.raw<ActiveCoach>();

  onMount(() => {
    void import("./hosts/ShellOverlays.svelte").then((m) => { ShellOverlays = m.default; }).catch(console.warn);
    void import("./hosts/StatusFooter.svelte").then((m) => { StatusFooter = m.default; }).catch(console.warn);
    void import("../batch/queue/ResumePrompt.svelte").then((m) => { ResumePrompt = m.default; }).catch(console.warn);
    void autosync.resetAfterReload().catch(console.warn);
    onboarding = bootOnboarding({ onChange: syncOnboarding });
    coaches = bootCoachMarks(onboarding, () => active, () => tourOpen, (next) => { coach = next; },
      (component) => { Coach = component; });
    const stop = watchOpenPaths((target) => {
      select(target);
      void onboarding?.onOpenPaths();
    });
    const sidecarErrors = events.libSidecarError.listen(({ payload }) =>
      toasts.show({ messageKey: payload.messageKey, severity: "warning" }));
    sidecarErrors.catch(console.warn);
    const sides = [...shell.querySelectorAll<HTMLElement>('aside[data-region="left"], aside[data-region="right"]')];
    const measure = () => {
      guideSpace = shell.clientWidth - sides.reduce((total, panel) => total + panel.offsetWidth, 0);
    };
    measure();
    const observer = typeof ResizeObserver === "undefined" ? undefined : new ResizeObserver(measure);
    observer?.observe(shell);
    for (const side of sides) observer?.observe(side);
    return () => {
      coaches?.stop();
      coaches = undefined;
      observer?.disconnect();
      stop();
      sidecarErrors.then((unlisten) => unlisten()).catch(console.warn);
    };
  });

  // shortcut: exports the open images; use the library selection once it exists (SPEC-U02).
  let ExportDialog = $state.raw<Component<{ imageIds: string[]; onclose: () => void }> | null>(null);
  let exporting = $state.raw<string[] | null>(null);
  async function openExport() {
    try {
      const [mod, state] = await Promise.all([
        ExportDialog ? Promise.resolve(null) : import("../export/ExportDialog.svelte"),
        unwrap(commands.appGetState()).catch(console.warn),
      ]);
      if (mod) ExportDialog = mod.default;
      exporting = [...new Set(state?.openSessions.map((s) => s.imageId))];
    } catch (error) {
      failChunk(error);
    }
  }

  // REQ-U09-26: the page is a lazy chunk, fetched on first open.
  let SettingsPage = $state.raw<Component<{ onclose: () => void; level?: "oneclick" | "basic" | "advanced" }> | null>(null);
  let settingsOpen = $state(false);
  let shortcutSheetOpen = $state(false);
  async function openSettings() {
    SettingsPage ??= (await import("../settings/SettingsPage.svelte")).default;
    settingsOpen = true;
  }

  // REQ-U07-14: lazy, like the settings page.
  let Launcher = $state.raw<Component<{ onclose: () => void; onsetup: () => void; onstarttour: () => void }> | null>(null);
  let GuidedTour = $state.raw<Component<{ select: (module: ModuleId) => void; onclose: () => void }> | null>(null);
  let tourOpen = $state(false);
  async function startTour() {
    GuidedTour ??= (await import("../onboarding/tour/GuidedTour.svelte")).default;
    tourOpen = true;
  }
  let launcherOpen = $state(false);
  async function openLauncher() {
    Launcher ??= (await import("../onboarding/Launcher.svelte")).default;
    launcherOpen = true;
  }

  // SPEC-D07: lazy-loaded offline Open-source licenses screen.
  let OpenSourceLicenses = $state.raw<Component<{ onclose: () => void }> | null>(null);
  let licensesOpen = $state(false);
  async function openLicenses() {
    try {
      OpenSourceLicenses ??= (await import("../help/OpenSourceLicenses.svelte")).default;
      licensesOpen = true;
    } catch (error) {
      failChunk(error);
    }
  }

  const defaults: PanelsSettings_Serialize = {
    left_collapsed: false,
    right_collapsed: false,
    filmstrip_collapsed: false,
    left_width: 280,
    right_width: 320,
  };
  let pendingPanels = $state.raw<Partial<PanelsSettings_Serialize>>({});
  const panels = $derived({ ...defaults, ...settings.value?.ui?.panels, ...pendingPanels });
  const level = $derived(shellStore?.level ?? settings.value?.ui?.level ?? "basic");
  let panelSaveTimer: ReturnType<typeof setTimeout> | undefined;
  let panelSave = Promise.resolve();

  function setPanels(patch: Partial<PanelsSettings_Serialize>) {
    pendingPanels = { ...pendingPanels, ...patch };
    clearTimeout(panelSaveTimer);
    panelSaveTimer = setTimeout(savePanels, 500);
  }

  function savePanels() {
    clearTimeout(panelSaveTimer);
    panelSaveTimer = undefined;
    const patch = pendingPanels;
    // Keep newer edits visible while settings_set returns the saved settings snapshot.
    panelSave = panelSave
      .then(() => setSettings({ ui: { panels: patch } }))
      .catch(console.warn)
      .then(() => {
        if (pendingPanels === patch) pendingPanels = {};
      });
  }

  onDestroy(() => {
    if (panelSaveTimer !== undefined) savePanels();
    autosync.stop();
    unbindShortcuts();
  });

  const toggleSides = () => {
    const collapsed = !(panels.left_collapsed && panels.right_collapsed);
    setPanels({ left_collapsed: collapsed, right_collapsed: collapsed });
  };

  const action = (actionId: string, run: () => unknown): ShortcutAction => ({
    ...DEFAULT_SHORTCUTS.find((a) => a.actionId === actionId)!,
    run: () => void run(),
  });
  let library = $state.raw<LibraryPage>();
  const filmstrip = $derived(library?.filmstripImages() ?? []);
  const filmIndex = $derived(developRequest ? filmstrip.findIndex((item) => item?.imageId === developRequest?.imageId) : -1);
  const autosync = createAutoSyncStore((error) => {
    if (error instanceof LiteRawError) showIpcError(error.ipc);
    else console.warn(error);
  });
  $effect(() => {
    const selection = library?.autoSyncSelection();
    if (selection) untrack(() => autosync.select(selection));
  });

  const actions = [
    { ...action("batch.autosync.toggle", autosync.toggle), toolKey: "batch.autosync.toggle", enabledWhen: () => autosync.canToggle },
    ...["edit.copy_settings", "edit.paste_settings", "edit.sync"].map((id) => ({
      ...action(id, () => library?.runBatch(id)),
      enabledWhen: () => active === "library" && (library?.batchEnabled(id) ?? false),
    })),
    ...MODULES.map((m) => action(`shell.module_${m}`, () => select(m))),
    action("file.export", openExport),
    {
      ...action("edit.auto", () => develop && autoTone(develop.committer, develop.store.sessionId)),
      enabledWhen: () => active === "edit" && !!develop,
    },
    action("settings.open", openSettings),
    action("shell.shortcut_sheet", () => (shortcutSheetOpen = true)),
    { ...action("shell.toggle_panels", toggleSides), enabledWhen: () => helpController.state.phase !== "l2" },
    action("shell.switch_language", () => setLocale(locale.current === "vi" ? "en" : "vi")),
  ];
  const registry = createShortcutRegistry((toolKey) => t(`${toolKey}.label`));
  actions.forEach((a) => registry.register(a));
  function registerDevelopActions(next: ShortcutAction[]) {
    next.forEach((a) => registry.register(a));
    const sc = settings.value?.shortcuts;
    if (sc) registry.applyOverrides(sc.preset, sc.overrides);
  }
  const undoRouter = createUndoRouter({
    getModule: () => active,
    libraryUndo: { undo: () => library?.undoBatch() ?? false, redo: () => false },
    getSessionId: () => develop?.store.sessionId ?? null,
  });
  const undoActions: ShortcutAction[] = [];
  registerUndoActions(
    {
      register(a) {
        registry.register(a);
        undoActions.push(a);
      },
    },
    undoRouter,
  );
  const unbindShortcuts = bindShortcutRegistry(registry);

  $effect(() => {
    const sc = settings.value?.shortcuts;
    if (sc) registry.applyOverrides(sc.preset, sc.overrides);
  });

  function openGuide() {
    const sourceKey = "common.shell.help";
    const detail = { anchor: tTool(sourceKey, "guide_anchor"), sourceKey };
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail }));
  }
  // Menu only: F1 belongs to the help system, so it is not registered with the dispatcher.
  // The tour launcher has no key binding, so it has no DEFAULT_SHORTCUTS entry either.
  const tour: ShortcutAction = { actionId: "shell.tour", keys: [], scope: "global", toolKey: "common.shell.help", run: () => void openLauncher() };
  const licenses: ShortcutAction = { actionId: "shell.licenses", keys: [], scope: "global", toolKey: "common.shell.help", run: () => void openLicenses() };
  // Menu only, like the tour: no key binding.
  const resetAllEdits: ShortcutAction = {
    actionId: "edit.reset_all",
    keys: [],
    scope: "edit",
    toolKey: "edit.panel.reset_all",
    run: () => (develop ? resetAll(develop.committer) : undefined),
    enabledWhen: () => active === "edit" && !!develop,
  };
  const menuActions = [...actions, ...undoActions, action("shell.guide", openGuide), tour, licenses, resetAllEdits];

  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented) return;
    if (active === "retouch" && event.key === "Tab" && document.activeElement?.closest('[data-panel="retouch.skin"]')) return;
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
    const inGuide = document.activeElement?.closest("[data-guide-drawer]");
    const at = regions.findIndex((r) => r.contains(document.activeElement) || (inGuide && r.dataset.region === "right"));
    const step = event.shiftKey ? -1 : 1;
    const next = at < 0 ? (event.shiftKey ? -1 : 0) : at + step;
    const region = regions.at(next % regions.length);
    const destination = region?.closest("[inert]")
      ? shell.querySelector<HTMLElement>("[data-guide-drawer]")
      : region;
    destination?.focus();
  }
</script>

<svelte:window onkeydown={onkeydown} />

{#snippet autosyncControl()}
  <AutoSyncToggle {autosync} />
{/snippet}

{#snippet modeSwitchControl()}
  {#if active !== "library" && ModeSwitch && shellStore}
    <ModeSwitch store={shellStore} onerror={(e) => (e instanceof LiteRawError ? showIpcError(e.ipc) : console.warn(e))} />
  {/if}
{/snippet}

<div
  class="shell"
  bind:this={shell}
  style:--film-h={panels.filmstrip_collapsed ? "2rem" : "6rem"}
>
  <header data-region="top" tabindex="-1" aria-label={t("common.shell.region.top")}>
    <TopBar modules={MODULES} {active} {visited} actions={menuActions} onselect={select} onguide={openGuide} onsettings={openSettings} modeSwitch={modeSwitchControl} />
  </header>
  <SidePanel
    side="left"
    registry={panelRegistry ?? (develop ? guidePanels : undefined)}
    panelProps={develop}
    module={active}
    {level}
    label={t("common.shell.region.left")}
    collapsed={panels.left_collapsed}
    width={panels.left_width}
    ontoggle={() => setPanels({ left_collapsed: !panels.left_collapsed })}
    onresize={(width) => setPanels({ left_width: width })}
  />
  <main data-region="main" tabindex="-1" aria-label={t("common.shell.region.main")}>
    {#each [...visited] as module (module)}
      <!-- Edit and Retouch share one canvas: the two panels swap names while Retouch is active. -->
      {@const shown = active !== "retouch" ? module : module === "edit" ? "retouch" : module === "retouch" ? "edit" : module}
      <div
        class="module"
        role="tabpanel"
        id="module-{shown}"
        aria-labelledby="tab-{shown}"
        data-module={shown}
        hidden={shown !== active}
        inert={shown !== active}
      >
        {#if module === "library"}
          <LibraryPage bind:this={library} register={(a) => registry.register(a)} onopenimage={openDevelop} {autosyncControl} />
        {:else if module === "edit" && DevelopWorkspace && canvasModule}
          <DevelopWorkspace {canvasModule} request={developRequest} visible={developing(active)} retouch={active === "retouch"} register={registerDevelopActions}
            ondevelop={(next) => { develop = next; }} onzoom={(scale) => { zoom = scale; }} />
        {:else if module === "export" && QueueView}
          <QueueView nameOf={(id) => filmstrip.find((item) => item?.imageId === id)?.filename} />
        {/if}
      </div>
    {/each}
    {#if ShellOverlays}<ShellOverlays />{/if}
  </main>
  {#snippet developWarning()}
    {#if DevelopWarningBanner}
      <DevelopWarningBanner />
    {/if}
  {/snippet}
  <div class="right">
    <GuideDrawerHost module={active} space={guideSpace} registry={guidePanels} {level} ontry={tryDevelop} onerror={failChunk}>
      <SidePanel
        side="right"
        registry={panelRegistry ?? (develop ? guidePanels : undefined)}
        panelProps={develop}
        top={active === "edit" ? developWarning : undefined}
        bottom={active === "edit" ? autosyncControl : undefined}
        module={active}
        {level}
        label={t("common.shell.region.right")}
        collapsed={panels.right_collapsed}
        width={panels.right_width}
        ontoggle={() => setPanels({ right_collapsed: !panels.right_collapsed })}
        onresize={(width) => setPanels({ right_width: width })}
      />
    </GuideDrawerHost>
  </div>
  <FilmstripSlot
    label={t("common.shell.region.filmstrip")}
    collapsed={panels.filmstrip_collapsed}
    ontoggle={() => setPanels({ filmstrip_collapsed: !panels.filmstrip_collapsed })}
  >
    {#if developing(active) && filmIndex >= 0}
      <Filmstrip items={filmstrip} index={filmIndex} onindex={(index) => {
        const item = filmstrip[index];
        if (item) openDevelop(item.imageId);
      }} />
    {/if}
  </FilmstripSlot>
  <footer data-region="status" tabindex="-1" aria-label={t("common.shell.region.status")}>
    {#if StatusFooter}<StatusFooter zoom={developing(active) ? zoom : undefined} />{/if}
    <span aria-live="polite">{autosync.state?.enabled
      ? t("common.batch.autosync_targets", { count: autosync.state.targets }) : ""}</span>
  </footer>
</div>
{#if !settingsOpen}<ToastHost />{/if}
{#if obMode === "banner" && ObBanner}
  <ObBanner onopen={() => void onboarding?.openWizard()} ondismiss={() => onboarding?.dismissBanner()} />
{/if}
{#if obMode === "wizard" && ObWizard && obState}
  <ObWizard
    initial={obState}
    onstarttour={() => void startTour()}
    onfinish={(next) => {
      onboarding?.finish(next);
      coaches?.setPrefs(next);
      select("library");
    }}
  />
{/if}
{#if launcherOpen && Launcher}
  <Launcher onclose={() => (launcherOpen = false)} onsetup={() => void onboarding?.openWizard()} onstarttour={() => void startTour()} />
{/if}
{#if coach && Coach}
  <Coach mark={coach.mark} target={coach.target} ondismiss={(disableAll) => coaches?.dismiss(disableAll)} />
{/if}
{#if tourOpen && GuidedTour}<GuidedTour {select} onclose={() => (tourOpen = false)} />{/if}
{#if shortcutSheetOpen}<ShortcutSheet {registry} onclose={() => (shortcutSheetOpen = false)} />{/if}
{#if licensesOpen && OpenSourceLicenses}<OpenSourceLicenses onclose={() => (licensesOpen = false)} />{/if}
{#if settingsOpen && SettingsPage}<SettingsPage {level} onclose={() => (settingsOpen = false)} />{/if}
<DialogHost />
{#if ResumePrompt}<ResumePrompt onview={() => select("export")} />{/if}
{#if exporting && ExportDialog}<ExportDialog imageIds={exporting} onclose={() => (exporting = null)} />{/if}

<style>
  /* index.html's skeleton repeats these tracks */
  .shell {
    display: grid;
    grid-template:
      "top top top" 3rem
      "left main right" minmax(0, 1fr)
      "filmstrip filmstrip filmstrip" var(--film-h, 6rem)
      "status status status" 1.5rem
      / minmax(0, max-content) minmax(480px, 1fr) minmax(0, max-content);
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
  .right { grid-area: right; min-height: 0; }
  :global(aside[data-region="left"]) {
    grid-area: left;
    border-right: 1px solid var(--border);
  }
  main {
    grid-area: main;
    position: relative;
    background: var(--bg-canvas-dark);
  }
  :global(aside[data-region="right"]) {
    border-left: 1px solid var(--border);
  }
  :global(nav[data-region="filmstrip"]) {
    grid-area: filmstrip;
    border-top: 1px solid var(--border);
  }
  footer {
    grid-area: status;
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
</style>
