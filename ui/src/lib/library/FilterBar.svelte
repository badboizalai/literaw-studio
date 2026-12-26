<!-- Library filter and sort toolbar (SPEC-U02 REQ-U02-15, REQ-U02-29). -->
<script module lang="ts">
  import { SvelteMap } from "svelte/reactivity";
  import type { LibFilter_Deserialize, LibSort } from "../ipc/bindings";

  export interface FolderFilterState {
    filter: LibFilter_Deserialize;
    sort: LibSort;
  }

  /** Session-scoped filter & sort memory per folderId (REQ-U02-15). */
  const sessionFilters = new SvelteMap<string, FolderFilterState>();

  export function defaultSort(): LibSort {
    return { by: "name", desc: false };
  }

  export function isFilterEmpty(f: LibFilter_Deserialize): boolean {
    return (
      f.minRating === undefined &&
      f.exactRating === undefined &&
      f.flag === undefined &&
      (f.labels === undefined || f.labels === null || f.labels.length === 0) &&
      f.edited === undefined &&
      (f.kinds === undefined || f.kinds === null || f.kinds.length === 0) &&
      f.isoMin === undefined &&
      f.isoMax === undefined &&
      f.camera === undefined
    );
  }

  function cloneFilter(f: LibFilter_Deserialize): LibFilter_Deserialize {
    const out: LibFilter_Deserialize = {};
    if (f.minRating !== undefined && f.minRating !== null) out.minRating = f.minRating;
    if (f.exactRating !== undefined && f.exactRating !== null) out.exactRating = f.exactRating;
    if ("flag" in f && f.flag !== undefined) out.flag = f.flag;
    if (f.labels && f.labels.length > 0) out.labels = [...f.labels];
    if (f.edited !== undefined && f.edited !== null) out.edited = f.edited;
    if (f.kinds && f.kinds.length > 0) out.kinds = [...f.kinds];
    if (f.isoMin !== undefined && f.isoMin !== null) out.isoMin = f.isoMin;
    if (f.isoMax !== undefined && f.isoMax !== null) out.isoMax = f.isoMax;
    if (f.camera !== undefined && f.camera !== null && f.camera !== "") out.camera = f.camera;
    return out;
  }

  export function clearSessionFilters(): void {
    sessionFilters.clear();
  }
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { help } from "../help/help.action";
  import { t } from "../i18n";
  import type { ColorLabel, ImageKind, SortBy } from "../ipc/bindings";

  type RatingMode = "min" | "exact";
  type FlagChoice = "any" | "pick" | "reject" | "none";
  type EditedChoice = "any" | "yes" | "no";

  const LABELS: readonly ColorLabel[] = ["red", "yellow", "green", "blue", "purple"];
  const KINDS: readonly ImageKind[] = ["raw", "jpeg", "tiff", "png"];
  const STARS: readonly number[] = [0, 1, 2, 3, 4, 5];

  let {
    folderId,
    cameras = [],
    filter = $bindable<LibFilter_Deserialize>({}),
    sort = $bindable<LibSort>(defaultSort()),
    onchange,
  }: {
    folderId: string;
    cameras?: string[];
    filter?: LibFilter_Deserialize;
    sort?: LibSort;
    onchange?: (nextFilter: LibFilter_Deserialize, nextSort: LibSort) => void;
  } = $props();

  let ratingMode = $state<RatingMode>("min");
  let ratingValue = $state<string>("any");
  let flagChoice = $state<FlagChoice>("any");
  let selectedLabels = $state<ColorLabel[]>([]);
  let editedChoice = $state<EditedChoice>("any");
  let selectedKinds = $state<ImageKind[]>([]);
  let isoMinText = $state<string | number | null>("");
  let isoMaxText = $state<string | number | null>("");
  let cameraValue = $state<string>("");
  let sortBy = $state<SortBy>("name");
  let sortDesc = $state<boolean>(false);

  let activeFolder = $state<string | null>(null);

  function loadFromState(f: LibFilter_Deserialize, s: LibSort) {
    if (f.exactRating !== undefined && f.exactRating !== null) {
      ratingMode = "exact";
      ratingValue = String(f.exactRating);
    } else if (f.minRating !== undefined && f.minRating !== null) {
      ratingMode = "min";
      ratingValue = String(f.minRating);
    } else {
      ratingMode = "min";
      ratingValue = "any";
    }

    if (!("flag" in f) || f.flag === undefined) flagChoice = "any";
    else if (f.flag === null) flagChoice = "none";
    else flagChoice = f.flag;

    selectedLabels = f.labels ? [...f.labels] : [];
    editedChoice = f.edited === true ? "yes" : f.edited === false ? "no" : "any";
    selectedKinds = f.kinds ? [...f.kinds] : [];
    isoMinText = f.isoMin !== undefined && f.isoMin !== null ? String(f.isoMin) : "";
    isoMaxText = f.isoMax !== undefined && f.isoMax !== null ? String(f.isoMax) : "";
    cameraValue = f.camera ?? "";
    sortBy = s.by;
    sortDesc = s.desc;
  }

  function buildFilter(): LibFilter_Deserialize {
    const next: LibFilter_Deserialize = {};
    if (ratingValue !== "any") {
      const n = Number.parseInt(ratingValue, 10);
      if (!Number.isNaN(n) && n >= 0 && n <= 5) {
        if (ratingMode === "exact") next.exactRating = n;
        else next.minRating = n;
      }
    }
    if (flagChoice === "none") next.flag = null;
    else if (flagChoice === "pick" || flagChoice === "reject") next.flag = flagChoice;

    if (selectedLabels.length > 0) next.labels = [...selectedLabels];
    if (editedChoice === "yes") next.edited = true;
    else if (editedChoice === "no") next.edited = false;

    if (selectedKinds.length > 0) next.kinds = [...selectedKinds];

    const parsedMin = parseIso(isoMinText);
    if (parsedMin !== undefined) next.isoMin = parsedMin;
    const parsedMax = parseIso(isoMaxText);
    if (parsedMax !== undefined) next.isoMax = parsedMax;

    if (cameraValue !== "") next.camera = cameraValue;
    return next;
  }

  function parseIso(raw: string | number | null | undefined): number | undefined {
    if (raw === null || raw === undefined) return undefined;
    if (typeof raw === "number") return Number.isFinite(raw) && raw >= 0 ? Math.trunc(raw) : undefined;
    const trimmed = raw.trim();
    if (trimmed === "") return undefined;
    const n = Number.parseInt(trimmed, 10);
    return Number.isFinite(n) && n >= 0 ? n : undefined;
  }

  function commit() {
    const nextFilter = buildFilter();
    const nextSort: LibSort = { by: sortBy, desc: sortDesc };
    filter = nextFilter;
    sort = nextSort;
    sessionFilters.set(folderId, { filter: cloneFilter(nextFilter), sort: { ...nextSort } });
    onchange?.(nextFilter, nextSort);
  }

  // Restore saved session state when switching folders (REQ-U02-15).
  $effect(() => {
    const nextFolder = folderId;
    untrack(() => {
      if (activeFolder === nextFolder) return;
      if (activeFolder !== null) {
        sessionFilters.set(activeFolder, {
          filter: cloneFilter(buildFilter()),
          sort: { by: sortBy, desc: sortDesc },
        });
      }
      activeFolder = nextFolder;
      const saved = sessionFilters.get(nextFolder);
      if (saved) {
        const restoredFilter = cloneFilter(saved.filter);
        const restoredSort: LibSort = { ...saved.sort };
        loadFromState(restoredFilter, restoredSort);
        filter = restoredFilter;
        sort = restoredSort;
        onchange?.(restoredFilter, restoredSort);
      } else {
        const initialFilter = cloneFilter(filter);
        const initialSort: LibSort = { ...sort };
        loadFromState(initialFilter, initialSort);
        sessionFilters.set(nextFolder, { filter: initialFilter, sort: initialSort });
      }
    });
  });

  function toggleLabel(label: ColorLabel) {
    selectedLabels = selectedLabels.includes(label)
      ? selectedLabels.filter((l) => l !== label)
      : [...selectedLabels, label];
    commit();
  }

  function toggleKind(kind: ImageKind) {
    selectedKinds = selectedKinds.includes(kind)
      ? selectedKinds.filter((k) => k !== kind)
      : [...selectedKinds, kind];
    commit();
  }

  function clearFilters() {
    ratingMode = "min";
    ratingValue = "any";
    flagChoice = "any";
    selectedLabels = [];
    editedChoice = "any";
    selectedKinds = [];
    isoMinText = "";
    isoMaxText = "";
    cameraValue = "";
    commit();
  }

  function toggleSortDir() {
    sortDesc = !sortDesc;
    commit();
  }

  const labelKey = (label: ColorLabel) => `common.library_filter.label_${label}` as const;
  const kindKey = (kind: ImageKind) => `common.library_filter.kind_${kind}` as const;
  const hasActiveFilter = $derived(!isFilterEmpty(filter));
</script>

<div
  class="filter-bar"
  role="toolbar"
  aria-label={t("library.filter.bar.label")}
  data-filter-bar
>
  <div class="filter-group">
    <select
      aria-label={t("library.filter.rating.label")}
      data-filter-rating-mode
      use:help={"library.filter.rating"}
      bind:value={ratingMode}
      onchange={commit}
    >
      <option value="min">{t("common.library_filter.rating_mode_gte")}</option>
      <option value="exact">{t("common.library_filter.rating_mode_eq")}</option>
    </select>
    <select
      aria-label={t("library.filter.rating.label")}
      data-filter-rating
      use:help={"library.filter.rating"}
      bind:value={ratingValue}
      onchange={commit}
    >
      <option value="any">{t("common.library_filter.any")}</option>
      {#each STARS as n (n)}
        <option value={String(n)}>{t("common.library_filter.rating_stars", { stars: n })}</option>
      {/each}
    </select>
  </div>

  <select
    aria-label={t("library.filter.flag.label")}
    data-filter-flag
    use:help={"library.filter.flag"}
    bind:value={flagChoice}
    onchange={commit}
  >
    <option value="any">{t("common.library_filter.any")}</option>
    <option value="pick">{t("common.library_filter.flag_pick")}</option>
    <option value="reject">{t("common.library_filter.flag_reject")}</option>
    <option value="none">{t("common.library_filter.flag_none")}</option>
  </select>

  <div class="filter-group" role="group" aria-label={t("library.filter.label.label")}>
    {#each LABELS as label (label)}
      <button
        type="button"
        data-filter-label={label}
        aria-pressed={selectedLabels.includes(label)}
        use:help={"library.filter.label"}
        onclick={() => toggleLabel(label)}
      >
        {t(labelKey(label))}
      </button>
    {/each}
  </div>

  <select
    aria-label={t("library.filter.edited.label")}
    data-filter-edited
    use:help={"library.filter.edited"}
    bind:value={editedChoice}
    onchange={commit}
  >
    <option value="any">{t("common.library_filter.any")}</option>
    <option value="yes">{t("common.library_filter.edited_yes")}</option>
    <option value="no">{t("common.library_filter.edited_no")}</option>
  </select>

  <div class="filter-group" role="group" aria-label={t("library.filter.file_type.label")}>
    {#each KINDS as kind (kind)}
      <button
        type="button"
        data-filter-kind={kind}
        aria-pressed={selectedKinds.includes(kind)}
        use:help={"library.filter.file_type"}
        onclick={() => toggleKind(kind)}
      >
        {t(kindKey(kind))}
      </button>
    {/each}
  </div>

  <div class="filter-group" role="group" aria-label={t("library.filter.iso.label")}>
    <input
      type="number"
      min="0"
      step="100"
      aria-label={t("common.library_filter.iso_min")}
      placeholder={t("common.library_filter.iso_min")}
      data-filter-iso-min
      use:help={"library.filter.iso"}
      bind:value={isoMinText}
      oninput={commit}
    />
    <input
      type="number"
      min="0"
      step="100"
      aria-label={t("common.library_filter.iso_max")}
      placeholder={t("common.library_filter.iso_max")}
      data-filter-iso-max
      use:help={"library.filter.iso"}
      bind:value={isoMaxText}
      oninput={commit}
    />
  </div>

  <select
    aria-label={t("library.filter.camera.label")}
    data-filter-camera
    use:help={"library.filter.camera"}
    bind:value={cameraValue}
    onchange={commit}
  >
    <option value="">{t("common.library_filter.any")}</option>
    {#each cameras as cam (cam)}
      <option value={cam}>{cam}</option>
    {/each}
  </select>

  <button
    type="button"
    data-filter-clear
    disabled={!hasActiveFilter}
    use:help={"library.filter.clear"}
    onclick={clearFilters}
  >
    {t("library.filter.clear.label")}
  </button>

  <div class="filter-group">
    <select
      aria-label={t("library.grid.sort.label")}
      data-sort-by
      use:help={"library.grid.sort"}
      bind:value={sortBy}
      onchange={commit}
    >
      <option value="name">{t("common.library_filter.sort_name")}</option>
      <option value="captureTime">{t("common.library_filter.sort_capture_time")}</option>
      <option value="modifiedTime">{t("common.library_filter.sort_modified_time")}</option>
    </select>
    <button
      type="button"
      data-sort-dir
      aria-pressed={sortDesc}
      use:help={"library.grid.sort"}
      onclick={toggleSortDir}
    >
      {sortDesc ? t("common.library_filter.sort_desc") : t("common.library_filter.sort_asc")}
    </button>
  </div>
</div>

<style>
  .filter-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding: 0.375rem 0.5rem;
  }

  .filter-group {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
  }
</style>
