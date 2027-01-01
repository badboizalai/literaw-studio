<script lang="ts">
  import { onMount, tick } from "svelte";
  import { t } from "../../i18n";
  import { commands, events, type QueuedJob_Serialize } from "../../ipc/bindings";
  import { LiteRawError, unwrap } from "../../ipc/client";
  import { dialogs } from "../../shell/hosts/DialogHost.svelte";
  import { showIpcError } from "../../shell/hosts/showIpcError";
  import QueueRow from "./QueueRow.svelte";

  let { nameOf = () => undefined }: { nameOf?: (id: string) => string | undefined } = $props();

  // REQ-U08-26: progress is read out at most once every 5 s.
  const ANNOUNCE_MS = 5000;
  let jobs = $state.raw<QueuedJob_Serialize[]>([]);
  let announcement = $state("");
  let announcedAt = 0;
  let dragged: string | undefined;
  let latest = 0;
  let list = $state<HTMLElement>();

  function fail(error: unknown) {
    if (error instanceof LiteRawError) showIpcError(error.ipc);
    else console.warn(error);
  }

  // Events carry no errors and no finished jobs, so the list is read again after each change.
  async function refresh() {
    const current = ++latest;
    try {
      const reply = await unwrap(commands.expQueueList());
      if (current === latest) jobs = reply.jobs as QueuedJob_Serialize[];
    } catch (error) {
      fail(error);
    }
  }

  async function move(job: QueuedJob_Serialize, position: number) {
    const queued = jobs.filter((j) => j.state === "queued" && j.kind.startsWith("export."));
    if (position < 0 || position >= queued.length || position === job.position) return;
    try {
      const current = ++latest;
      const reply = await unwrap(commands.expQueueReorder(job.jobId, position));
      if (current === latest) jobs = reply.jobs as QueuedJob_Serialize[];
      await tick();
      list?.querySelector<HTMLElement>(`[data-job="${job.jobId}"]`)?.focus();
    } catch (error) {
      fail(error);
    }
  }

  async function act(job: QueuedJob_Serialize, action: "pause" | "resume" | "cancel" | "discard" | "retry_failed") {
    const id = job.jobId;
    try {
      if (action === "cancel") {
        const ok = await dialogs.confirm({
          titleKey: "common.queue.confirm_cancel.title",
          bodyKey: "common.queue.confirm_cancel.body",
          primaryKey: "batch.queue.cancel.label",
          cancelKey: "common.queue.keep",
          danger: true,
        });
        if (!ok) return;
        await unwrap(commands.jobCancel(id));
      } else if (action === "pause") await unwrap(commands.expPause(id));
      else if (action === "resume") await unwrap(commands.expResume(id));
      else if (action === "discard") await unwrap(commands.expQueueDiscard(id));
      else await unwrap(commands.expQueueRetryFailed(id));
    } catch (error) {
      fail(error);
    }
    await refresh();
  }

  onMount(() => {
    const listeners = [
      events.jobQueueChanged.listen(() => void refresh()),
      events.jobProgress.listen(({ payload: p }) => {
        jobs = jobs.map((j) => (j.jobId === p.jobId ? { ...j, done: p.done, total: p.total, etaS: p.etaS ?? null } : j));
        if (Date.now() - announcedAt < ANNOUNCE_MS) return;
        announcedAt = Date.now();
        announcement = t("common.queue.announce", { done: p.done, total: p.total });
      }),
    ];
    for (const listener of listeners) listener.catch(console.warn);
    void refresh();
    return () => {
      for (const listener of listeners) void listener.then((stop) => stop()).catch(console.warn);
    };
  });
</script>

<svelte:window onpointerup={() => { dragged = undefined; }} />

<section aria-labelledby="queue-title">
  <h2 id="queue-title">{t("common.queue.title")}</h2>
  <p class="live" aria-live="polite">{announcement}</p>
  {#if jobs.length}
    <ul class="jobs" bind:this={list}>
      {#each jobs as job (job.jobId)}
        <QueueRow
          {job}
          {nameOf}
          onaction={(action) => void act(job, action)}
          onmove={(step) => void move(job, (job.position ?? 0) + step)}
          ondrag={() => { dragged = job.jobId; }}
          ondrop={() => {
            const source = jobs.find((j) => j.jobId === dragged);
            if (source && job.position != null) void move(source, job.position);
          }}
        />
      {/each}
    </ul>
  {:else}
    <p>{t("common.queue.empty")}</p>
  {/if}
</section>

<style>
  section { padding: var(--sp-4); }
  .jobs {
    display: grid;
    gap: var(--sp-2);
    padding: 0;
    list-style: none;
  }
  .live {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
