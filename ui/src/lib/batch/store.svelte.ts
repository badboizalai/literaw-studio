import { SvelteMap } from "svelte/reactivity";
import { commands, events, type BatchStarted, type CopyGroup, type JobDone, type JobFailed_Serialize, type SyncReport_Serialize } from "../ipc/bindings";
import { LiteRawError, unwrap } from "../ipc/client";

export const defaultGroups = ["tone", "color", "look", "detail", "effects", "wb", "optics"] as const;
export const visibleGroups = [...defaultGroups, "crop_aspect", "crop", "masks"] as const;

export function initialGroups(saved: unknown): CopyGroup[] {
  const groups = Array.isArray(saved) ? visibleGroups.filter((group) => saved.includes(group)) : [];
  return groups.length ? groups : [...defaultGroups];
}

export function groupTool(group: Exclude<CopyGroup, "liquify">) {
  return group === "retouch" ? "preset.group.retouch" : `batch.group.${group}` as const;
}

type Terminal = { done: JobDone } | { failed: JobFailed_Serialize } | { cancelled: true };
type Result = Awaited<ReturnType<typeof commands.batchPaste>>;

export function createBatchStore(fail: (error: unknown) => void) {
  let copiedGroups = $state.raw<CopyGroup[]>();
  let busy = $state(false);
  let report = $state.raw<SyncReport_Serialize>();
  let lastBatch = $state<string>();
  let undoOffer = $state<string>();
  let revision = 0;
  let listening: Promise<unknown>;
  let receive: ((id: string, event: Terminal) => void) | undefined;

  function connect() {
    const subscriptions = [
      events.jobDone.listen(({ payload }) => receive?.(payload.jobId, { done: payload })),
      events.jobFailed.listen(({ payload }) => receive?.(payload.jobId, { failed: payload })),
      events.jobCancelled.listen(({ payload }) => receive?.(payload.jobId, { cancelled: true })),
    ];
    listening = Promise.all(subscriptions);
    void listening.catch(fail);
    return () => subscriptions.forEach((sub) => void sub.then((stop) => stop(), () => {}));
  }

  async function run(invoke: () => Promise<Result>, undoId?: string) {
    if (busy) return;
    busy = true;
    const startedAt = revision;
    const early = new SvelteMap<string, Terminal>();
    let started: BatchStarted | undefined;

    function finish(event: Terminal) {
      receive = undefined;
      busy = false;
      if ("failed" in event) fail(new LiteRawError(event.failed.error));
      if (!("done" in event)) return;
      report = event.done.summary as SyncReport_Serialize;
      if (undoId) {
        const retry = report.failedCount > 0 || report.skipped.some(({ reason }) => reason === "locked" || reason === "readonly");
        undoOffer = retry ? undoId : undefined;
      } else {
        undoOffer = report.ok > 0 ? report.batchId : undefined;
      }
      if (undoId && lastBatch === undoId) lastBatch = undoOffer;
      if (!undoId && undoOffer && revision === startedAt) lastBatch = undoOffer;
    }

    try {
      await listening;
      // A small batch can emit its terminal event before the invoking promise resolves.
      receive = (id, event) => {
        if (!started) early.set(id, event);
        else if (id === started.jobId) finish(event);
      };
      started = await unwrap(invoke());
      const event = early.get(started.jobId);
      if (event) finish(event);
      early.clear();
    } catch (e) {
      receive = undefined;
      busy = false;
      fail(e);
    }
  }

  return {
    connect,
    get copiedGroups() { return copiedGroups; },
    get busy() { return busy; },
    get report() { return report; },
    get undoOffer() { return undoOffer; },
    dismiss() { report = undefined; },
    metadataEdited() {
      revision++;
      lastBatch = undefined;
    },
    async copy(source: string, groups: CopyGroup[]) {
      busy = true;
      try {
        const result = await unwrap(commands.batchCopy(source, groups));
        copiedGroups = result.groups;
        return result;
      } finally {
        busy = false;
      }
    },
    paste: (targets: string[]) => run(() => commands.batchPaste({ targets, liquifyConfirmed: false })),
    sync: (source: string, targets: string[], groups: CopyGroup[]) =>
      run(() => commands.batchSync({ source, targets, groups, liquifyConfirmed: false })),
    async undo(id = lastBatch) {
      if (!id || busy) return false;
      await run(() => commands.batchUndo(id), id);
      return true;
    },
  };
}
