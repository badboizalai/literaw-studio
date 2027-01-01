<script lang="ts">
  import { onMount } from "svelte";
  import meta from "../../../../locales/_meta.json";
  import { help } from "../help/help.action";
  import { locale, t } from "../i18n";
  import { formatNumber } from "../i18n/format";
  import { commands, events } from "../ipc/bindings";
  import { unwrap } from "../ipc/client";

  // `zoom` is the image view's scale (1 = 100 %); omitted when no image is shown.
  let { zoom }: { zoom?: number } = $props();

  let gpu = $state<string | null>();
  let lost = $state(false);
  let memoryMb = $state<number>();
  // Insertion order = recency: the last entry is the job whose progress is shown.
  let jobs = $state.raw<[id: string, done: number, total: number, kind: string][]>([]);

  const intl = $derived(meta[locale.current as keyof typeof meta].intl);
  const num = (v: number) => formatNumber(v, intl);
  // REQ-U08-25: total progress over the export and batch jobs; other jobs count in other units.
  const progress = $derived.by(() => {
    const batch = jobs.filter((j) => /^(export|batch)\./.test(j[3]));
    const shown = batch.length ? batch : jobs.slice(-1);
    const total = shown.reduce((sum, j) => sum + j[2], 0);
    return total ? { done: shown.reduce((sum, j) => sum + j[1], 0), total } : undefined;
  });
  const without = (id: string) => jobs.filter((j) => j[0] !== id);

  async function poll() {
    if (document.visibilityState !== "visible") return;
    try {
      const m = await unwrap(commands.appGetMemory());
      memoryMb = m.workingSetMb + (m.webviewMb ?? 0);
    } catch (e) {
      console.warn(e);
    }
  }

  // The queue snapshot also holds jobs that have not reported progress yet.
  const sync = (queued: { jobId: string; kind: string; state: string; done: number; total: number }[]) => {
    jobs = queued
      .filter((j) => j.state === "queued" || j.state === "running" || j.state === "paused")
      .map((j) => [j.jobId, j.done, j.total, j.kind]);
  };

  onMount(() => {
    const end = (e: { payload: { jobId: string } }) => (jobs = without(e.payload.jobId));
    const unlisten = [
      events.jobProgress.listen(
        ({ payload: p }) => (jobs = [...without(p.jobId), [p.jobId, p.done, p.total, p.kind]]),
      ),
      events.jobQueueChanged.listen(({ payload }) => sync(payload.jobs)),
      events.jobDone.listen(end),
      events.jobFailed.listen(end),
      events.jobCancelled.listen(end),
      events.devDegraded.listen((e) => {
        if (e.payload.reason === "gpu_lost" || e.payload.reason === "cpu_fallback") lost = true;
      }),
    ].map((listener) => listener.catch(console.warn));
    unwrap(commands.appGetInfo()).then((info) => (gpu = info.gpu?.name ?? null), console.warn);
    void poll();
    unwrap(commands.expQueueList()).then((reply) => sync(reply.jobs)).catch(console.warn);
    const timer = setInterval(poll, 1000);
    return () => {
      clearInterval(timer);
      for (const u of unlisten) void u.then((stop) => stop?.()).catch(console.warn);
    };
  });

  const gpuName = $derived(lost ? t("common.status.gpu_degraded") : gpu === null ? "CPU" : gpu);
</script>

<!-- tabindex makes each tooltip reachable by keyboard. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="status">
  {#if zoom !== undefined}
    <span tabindex="0" data-status="zoom" use:help={"view.status.zoom"}
      >{t("common.status.zoom", { value: num(zoom * 100) })}</span
    >
  {/if}
  {#if gpuName !== undefined}
    <span tabindex="0" data-status="gpu" use:help={"view.status.gpu"}>{t("common.status.gpu", { name: gpuName })}</span>
  {/if}
  {#if memoryMb !== undefined}
    <span tabindex="0" data-status="memory" use:help={"view.status.memory"}
      >{t("common.status.memory", { mb: num(memoryMb) })}</span
    >
  {/if}
  <span tabindex="0" data-status="jobs" use:help={"view.status.jobs"}>
    {progress
      ? t("common.status.jobs_progress", { count: num(jobs.length), done: num(progress.done), total: num(progress.total) })
      : t("common.status.jobs", { count: num(jobs.length) })}
  </span>
</div>

<style>
  .status {
    display: flex;
    gap: var(--sp-4);
    padding: 0 var(--sp-3);
    white-space: nowrap;
  }
</style>
