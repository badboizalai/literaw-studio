<script lang="ts">
  import { help } from "../../help/help.action";
  import { has, t } from "../../i18n";
  import type { JobKind, QueuedJob_Serialize } from "../../ipc/bindings";

  type Action = "pause" | "resume" | "cancel" | "discard" | "retry_failed";
  let { job, nameOf, onaction, onmove, ondrag, ondrop }: {
    job: QueuedJob_Serialize;
    nameOf: (id: string) => string | undefined;
    onaction: (action: Action) => void;
    onmove: (step: -1 | 1) => void;
    ondrag: () => void;
    ondrop: () => void;
  } = $props();

  const kinds: Record<JobKind, "export" | "sync" | "match" | "scan" | "other"> = {
    "export.single": "export", "export.batch": "export", "batch.sync": "sync", "batch.match": "match",
    "batch.autosync": "sync", "batch.face_group": "other", scan: "scan", ai: "other", download: "other",
    thumbnail: "other", "gpu.switch": "other", "cache.scan": "other", "cache.clear": "other", "paths.move": "other",
    "preset.import_xmp": "other",
  };
  const isExport = $derived(job.kind.startsWith("export."));
  const movable = $derived(isExport && job.state === "queued");
  const finished = $derived(job.state === "done" || job.state === "failed" || job.state === "cancelled");
  const actions = $derived<Action[]>([
    ...(job.kind === "export.batch" && job.state === "running" ? ["pause" as const] : []),
    ...(job.state === "paused" ? ["resume" as const] : []),
    ...(finished ? [] : ["cancel" as const]),
    ...(finished && job.errors.length && isExport ? ["retry_failed" as const] : []),
    ...(finished || job.state === "paused" ? ["discard" as const] : []),
  ]);
  const eta = $derived(job.etaS == null ? "" : `${Math.floor(job.etaS / 60)}:${String(Math.round(job.etaS % 60)).padStart(2, "0")}`);
  const errorKey = (code: string) => {
    const key = `common.error.${code.slice(2).toLowerCase()}`;
    return has(key) ? key : "common.error.unknown";
  };

  function onkeydown(event: KeyboardEvent) {
    if (movable && event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      event.preventDefault();
      onmove(event.key === "ArrowUp" ? -1 : 1);
    } else if (event.key === "Escape" && !finished) {
      event.preventDefault();
      onaction("cancel");
    }
  }
</script>

<!-- A focusable row: Alt+arrows reorder and Esc cancels (REQ-U08-21, -25). -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<li
  tabindex="0"
  data-job={job.jobId}
  data-help-key="batch.queue.row"
  {@attach (node) => help(node, "batch.queue.row").destroy}
  class={{ movable }}
  {onkeydown}
  onpointerdown={(event) => {
    // Pointer events: Tauri's file drop swallows HTML5 drag and drop on Windows.
    if (movable && event.button === 0 && !(event.target as Element).closest("button, details")) ondrag();
  }}
  onpointerup={() => { if (movable) ondrop(); }}
>
  <div class="head">
    <strong>{t(`common.queue.kind.${kinds[job.kind]}`)}</strong>
    <span>{t(`common.queue.state.${job.state}`)}</span>
    {#if job.position != null}<span>{t("common.queue.position", { position: job.position + 1 })}</span>{/if}
    <span>{job.state === "cancelled" && isExport
      ? t("common.queue.exported", { done: job.done - job.errors.length, total: job.total })
      : `${job.done}/${job.total}`}</span>
    {#if eta && job.state === "running"}<span>{t("common.queue.eta", { time: eta })}</span>{/if}
  </div>
  {#if !finished && job.total > 0}
    <progress max={job.total} value={job.done} aria-label={t(`common.queue.kind.${kinds[job.kind]}`)}></progress>
  {/if}
  {#if job.errors.length}
    <details open={finished}>
      <summary data-help-key="batch.queue.row">{t("common.queue.errors", { count: job.errors.length })}</summary>
      <ul>
        {#each job.errors as [imageId, code], index (index)}
          <li>{nameOf(imageId) ?? ""} {t(errorKey(code))}</li>
        {/each}
      </ul>
    </details>
  {/if}
  <div class="actions">
    {#each actions as name (name)}
      {const tool = $derived(`batch.queue.${name}` as const)}
      <button type="button" data-help-key={tool} {@attach (node) => help(node, tool).destroy} onclick={() => onaction(name)}>
        {t(`batch.queue.${name}.label`)}
      </button>
    {/each}
  </div>
</li>

<style>
  li[data-job] {
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--bg-elevated);
  }
  li.movable { cursor: grab; user-select: none; }
  li:focus-visible {
    outline: 2px solid var(--accent);
  }
  .head, .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3);
  }
  progress { width: 100%; }
  details { max-height: 30vh; overflow: auto; }
</style>
