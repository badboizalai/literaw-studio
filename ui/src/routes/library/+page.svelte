<!-- Library module page, mounted by AppShell (this is a plain Vite app, not SvelteKit). -->
<script lang="ts">
  import { onMount, tick, type Snippet } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { help } from "../../lib/help/help.action";
  import { t } from "../../lib/i18n";
  import { commands, events, type ImageSummary_Serialize, type LibFilter_Deserialize, type LibSort } from "../../lib/ipc/bindings";
  import { LiteRawError, unwrap } from "../../lib/ipc/client";
  import BatchControls from "../../lib/library/BatchControls.svelte";
  import Compare from "../../lib/library/Compare.svelte";
  import Loupe from "../../lib/library/Loupe.svelte";
  import { metaActions, type MetaEdit } from "../../lib/library/gridKeys";
  import { emptySelection, select } from "../../lib/library/selection";
  import { showIpcError } from "../../lib/shell/hosts/showIpcError";
  import { toasts } from "../../lib/shell/hosts/ToastHost.svelte";
  import { DEFAULT_SHORTCUTS, type ShortcutAction } from "../../lib/shell/registry/shortcuts";

  let { register, autosyncControl, onopenimage }: {
    register: (action: ShortcutAction) => void;
    autosyncControl?: Snippet;
    onopenimage?: (imageId: string) => void;
  } = $props();

  const PAGE = 500; // lib_list_images limit
  const SORT: LibSort = { by: "name", desc: false };
  const COMPARE = () => import.meta.env.VITE_LIBRARY_COMPARE === "1"; // flag `library-compare`, off in the MVP

  let Grid = $state.raw<typeof import("../../lib/library/Grid.svelte").default | null>(null);
  let FilterBar = $state.raw<typeof import("../../lib/library/FilterBar.svelte").default | null>(null);
  let OfflineBanner = $state.raw<typeof import("../../lib/library/OfflineBanner.svelte").default | null>(null);
  let folderId = $state.raw<string>();
  let filter = $state.raw<LibFilter_Deserialize>({});
  let sort = $state.raw<LibSort>(SORT);
  let offline = $state(false);
  const camerasByFolder = new SvelteMap<string, string[]>();
  let items = $state.raw<(ImageSummary_Serialize | undefined)[]>([]);
  let selection = $state.raw(emptySelection);
  let cellSize = $state(160);
  let generation = 0;
  let batch = $state.raw<BatchControls>();
  let loupe = $state(false);
  let grid = $state<HTMLDivElement>();
  const current = $derived(Math.min(selection.focus, items.length - 1));
  let comparing = $state.raw<ReadonlySet<string>>();
  let compareFocus = $state(0);
  const compared = $derived(items.flatMap((item) => (item && comparing?.has(item.imageId) ? [item] : [])));

  // The loupe's image is the selection, so rating keys apply to what is on screen.
  function show(index: number) {
    if (index < 0 || index >= items.length) return;
    selection = select(selection, index, {}, (i) => items[i]?.imageId);
    loupe = true;
  }

  async function closeView() {
    loupe = false;
    comparing = undefined;
    await tick();
    grid?.querySelector<HTMLElement>('[role="grid"]')?.focus();
  }

  // Enter on a button must press it, and arrows in a field must move in the field.
  const focused = (selector: string) => !!document.activeElement?.closest(selector);
  const viewAction = (actionId: string, enabled: () => boolean, run: () => void): ShortcutAction => ({
    ...DEFAULT_SHORTCUTS.find((a) => a.actionId === actionId)!,
    enabledWhen: enabled,
    run,
  });
  const canOpen = () => !loupe && !comparing && items.length > 0 && !focused("button,a,select,dialog,[role=menu]");
  const canStep = () => loupe && !focused("input,select,dialog,[role=menu]");

  export function batchEnabled(action: string) { return batch?.enabled(action) ?? false; }
  export function runBatch(action: string) { void batch?.run(action); }
  export function autoSyncSelection() {
    const { primary, ids } = selection;
    return { folder: folderId, primary, targets: offline ? [] : [...ids].filter((id) => id !== primary) };
  }
  export function undoBatch() { return batch?.undo() ?? false; }
  export function filmstripImages() { return items; }

  function openCurrent() {
    const item = items[current];
    if (item) onopenimage?.(item.imageId);
  }

  function gridKey(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229 ||
      event.ctrlKey || event.altKey || event.shiftKey || event.metaKey || event.code !== "Enter") return;
    event.preventDefault();
    if (!event.repeat) openCurrent();
  }

  const fail = (e: unknown) => {
    if (e instanceof LiteRawError) showIpcError(e.ipc);
    else console.warn(e);
  };

  // shortcut: loads every summary of the folder (20 calls for 10k); page on demand if that is slow.
  async function load() {
    const folder = folderId;
    if (!folder) return;
    const run = ++generation;
    const query = filter;
    const order = sort;
    const next: ImageSummary_Serialize[] = [];
    for (;;) {
      const [page, mod] = await Promise.all([
        unwrap(commands.libListImages(folder, query, order, next.length, PAGE)),
        Grid ? Promise.resolve(null) : import("../../lib/library/Grid.svelte").catch((e) => {
          console.warn(e);
          toasts.show({ messageKey: "common.error.unknown", severity: "error" });
          return null;
        }),
      ]);
      if (run !== generation) return;
      if (mod) Grid = mod.default;
      if (!Grid) return;
      next.push(...page.items);
      const done = next.length >= page.total || !page.items.length;
      items = done ? [...next] : [...next, ...new Array<undefined>(page.total - next.length)];
      if (done) {
        if (Object.keys(query).length === 0) {
          camerasByFolder.set(folder, [...new Set(next.flatMap((item) => item.camera ? [item.camera] : []))].sort());
        }
        return;
      }
    }
  }

  async function openFolder() {
    const picked = await unwrap(commands.libPickFolder());
    if (!picked) return;
    if (folderId !== picked.folderId) {
      filter = {};
      sort = SORT;
    }
    folderId = picked.folderId;
    items = [];
    selection = emptySelection;
    loupe = false;
    comparing = undefined;
    if (!FilterBar) {
      void import("../../lib/library/FilterBar.svelte").then((m) => { FilterBar = m.default; }).catch(console.warn);
    }
    if (!OfflineBanner) {
      void import("../../lib/library/OfflineBanner.svelte").then((m) => { OfflineBanner = m.default; }).catch(console.warn);
    }
    await load(); // what the index already holds
    await unwrap(commands.libScanFolder(picked.folderId, false));
  }

  function patch(changes: ReadonlyMap<string, Partial<ImageSummary_Serialize>>) {
    items = items.map((item) => item && changes.has(item.imageId) ? { ...item, ...changes.get(item.imageId) } : item);
  }

  async function refresh(imageIds: string[]) {
    const fresh = (await unwrap(commands.libGetSummary(imageIds))) as ImageSummary_Serialize[];
    patch(new Map(fresh.map((item) => [item.imageId, item])));
  }

  async function apply(edit: MetaEdit) {
    if (offline) return;
    // While comparing, the keys act on the focused pane only (REQ-U02-18).
    const ids = comparing ? compared.slice(compareFocus, compareFocus + 1).map((item) => item.imageId) : [...selection.ids];
    if (!ids.length) return;
    patch(new Map(ids.map((id) => [id, edit]))); // REQ-U02-12: badges first
    try {
      if ("rating" in edit) await unwrap(commands.libSetRating(ids, edit.rating));
      else if ("flag" in edit) await unwrap(commands.libSetFlag(ids, edit.flag));
      else await unwrap(commands.libSetLabel(ids, edit.label));
      batch?.metadataEdited();
    } catch (e) {
      fail(e);
      await refresh(ids).catch(fail);
    }
  }

  // The shell registers once per page: modules stay mounted (REQ-U01-03).
  metaActions(apply).forEach((action) => register({ ...action, enabledWhen: () => !offline }));
  // svelte-ignore state_referenced_locally
  [
    { ...viewAction("library.loupe", canOpen, () => show(current)), keys: ["KeyE"] },
    viewAction("library.fullscreen", canOpen, () => show(current)),
    viewAction("library.next", canStep, () => show(current + 1)),
    viewAction("library.prev", canStep, () => show(current - 1)),
    viewAction("library.compare", () => COMPARE() && canOpen() && selection.ids.size >= 2 && selection.ids.size <= 4, () => {
      comparing = selection.ids;
      compareFocus = 0;
    }),
  ].forEach(register);

  onMount(() => {
    const subscriptions = [
      events.libScanProgress.listen(({ payload }) => {
        if (payload.folderId === folderId && payload.scanned >= payload.total) void load().catch(fail);
      }),
      events.libChanged.listen(({ payload }) => {
        if (payload.folderId !== folderId || payload.reason === "offline") return;
        const metaOnly = payload.reason === "meta" && payload.imageIds.length;
        void (metaOnly ? refresh(payload.imageIds) : load()).catch(fail);
      }),
      events.libThumbReady.listen(({ payload }) => patch(new Map([[payload.imageId, { thumbEtag: payload.etag }]]))),
    ];
    for (const s of subscriptions) s.catch(console.warn);
    return () => subscriptions.forEach((s) => s.then((stop) => stop()).catch(console.warn));
  });
</script>

<div class="library">
  <div class="bar">
    <button type="button" data-open-folder data-help-key="library.file.open" use:help={"library.file.open"} onclick={() => void openFolder().catch(fail)}>
      {t("library.file.open.label")}
    </button>
    <BatchControls bind:this={batch} {selection} {fail} {offline}
      nameOf={(id) => items.find((item) => item?.imageId === id)?.filename} />
    {@render autosyncControl?.()}
    <input type="range" min="96" max="512" step="16" bind:value={cellSize} data-help-key="library.grid.size" use:help={"library.grid.size"} aria-label={t("library.grid.size.label")} />
  </div>
  {#if folderId && OfflineBanner}
    <OfflineBanner {folderId} bind:offline />
  {/if}
  {#if folderId && FilterBar}
    <FilterBar {folderId} cameras={camerasByFolder.get(folderId)} bind:filter bind:sort onchange={() => {
      selection = emptySelection;
      loupe = false;
      comparing = undefined;
      void load().catch(fail);
    }} />
  {/if}
  <div class="body">
    {#if items.length && Grid}
      <!-- shortcut: no onviewport until the lib_set_viewport command exists (needs the service from T-U02-07). -->
      <!-- The grid stays laid out behind the loupe, so it keeps its scroll position. -->
      <div class="grid" class:behind={loupe || comparing} inert={loupe || !!comparing} role="presentation" bind:this={grid}
        onkeydown={gridKey}
        ondblclick={(e) => { if ((e.target as Element).closest('[role="gridcell"]')) openCurrent(); }}>
        <Grid total={items.length} {cellSize} {selection} itemAt={(i) => items[i]}
          oncontext={(x, y) => void batch?.openContext(x, y)} onselect={(next) => (selection = next)} />
      </div>
      {#if loupe}
        <div class="over"><Loupe {items} index={current} onindex={show} onclose={() => void closeView()} /></div>
      {:else if comparing}
        <div class="over">
          <Compare items={compared} focus={compareFocus} onfocus={(i) => (compareFocus = i)} onclose={() => void closeView()} />
        </div>
      {/if}
    {:else}
      <p>{t("common.library_grid.empty")}</p>
    {/if}
  </div>
</div>

<style>
  .library {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-panel);
  }
  .bar {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
    padding: 0.25rem 0.5rem;
  }
  .body {
    flex: 1;
    min-height: 0;
    position: relative;
  }
  .grid {
    height: 100%;
  }
  .behind {
    visibility: hidden;
  }
  .over {
    position: absolute;
    inset: 0;
  }
</style>
