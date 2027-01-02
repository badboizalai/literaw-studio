import { SvelteMap } from "svelte/reactivity";
import { commands, events, type AutoSyncState_Serialize, type BatchStarted, type CopyGroup, type JobDone, type JobFailed_Serialize, type SyncReport_Serialize } from "../ipc/bindings";
import { LiteRawError, normalizeError, unwrap } from "../ipc/client";

export const defaultGroups = ["tone", "color", "look", "detail", "effects", "wb", "optics"] as const;
export const visibleGroups = [...defaultGroups, "crop_aspect", "crop", "masks", "retouch", "liquify"] as const;

export type LiquifySummary = { images: number; faces: number; level: number };

export function initialGroups(saved: unknown): CopyGroup[] {
  const groups = Array.isArray(saved) ? visibleGroups.filter((group) => saved.includes(group)) : [];
  return groups.length ? groups : [...defaultGroups];
}

export function groupTool(group: CopyGroup) {
  return `batch.group.${group}` as const;
}

function extractLiquifySummary(error: unknown): LiquifySummary | undefined {
  const ipc = normalizeError(error);
  if (ipc.code !== "E_INVALID_ARG" || ipc.params?.path !== "groups") return undefined;
  const { images, faces, level } = ipc.params;
  if (typeof images !== "number" || typeof faces !== "number" || typeof level !== "number") return undefined;
  return { images, faces, level };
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

  // `partial`: the job writes while it runs, so a cancelled one can still be undone.
  async function run(invoke: () => Promise<Result>, undoId?: string, partial = false) {
    if (busy) return;
    busy = true;
    const startedAt = revision;
    const early = new SvelteMap<string, Terminal>();
    let started: BatchStarted | undefined;

    function finish(event: Terminal) {
      receive = undefined;
      busy = false;
      if ("failed" in event) fail(new LiteRawError(event.failed.error));
      if ("cancelled" in event && partial && revision === startedAt) lastBatch = started?.batchId;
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

  async function probeLiquify(invoke: () => Promise<Result>): Promise<LiquifySummary | undefined> {
    if (busy) return undefined;
    busy = true;
    try {
      const reply = await invoke();
      if (reply.status === "error") {
        const summary = extractLiquifySummary(reply.error);
        if (summary) return summary;
        fail(new LiteRawError(normalizeError(reply.error)));
      }
      return undefined;
    } catch (e) {
      fail(e);
      return undefined;
    } finally {
      busy = false;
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
    previewPasteLiquify: (targets: string[], retouchScale?: number) =>
      probeLiquify(() => commands.batchPaste({ targets, liquifyConfirmed: false, ...(retouchScale === undefined ? {} : { retouchScale }) })),
    previewSyncLiquify: (source: string, targets: string[], groups: CopyGroup[], retouchScale?: number) =>
      probeLiquify(() => commands.batchSync({ source, targets, groups, liquifyConfirmed: false, ...(retouchScale === undefined ? {} : { retouchScale }) })),
    paste: (targets: string[], retouchScale?: number, liquifyConfirmed = false) =>
      run(() => commands.batchPaste({ targets, liquifyConfirmed, ...(retouchScale === undefined ? {} : { retouchScale }) })),
    sync: (source: string, targets: string[], groups: CopyGroup[], retouchScale?: number, liquifyConfirmed = false) =>
      run(() => commands.batchSync({ source, targets, groups, liquifyConfirmed, ...(retouchScale === undefined ? {} : { retouchScale }) })),
    match: (reference: string, targets: string[], exposure: boolean, wb: boolean) =>
      run(() => commands.batchMatch({ reference, targets, exposure, wb }), undefined, true),
    async undo(id = lastBatch) {
      if (!id || busy) return false;
      await run(() => commands.batchUndo(id), id);
      return true;
    },
  };
}

type AutoSyncSelection = { folder?: string; primary?: string; targets: string[] };

export function createAutoSyncStore(fail: (error: unknown) => void) {
  let selection = $state.raw<AutoSyncSelection>({ targets: [] });
  let state = $state.raw<AutoSyncState_Serialize>();
  let busy = $state(false);
  let requested = false;
  let revision = 0;
  let queue = Promise.resolve();
  const canEnable = ({ primary, targets }: AutoSyncSelection) =>
    !!primary && targets.length > 0 && targets.length <= 1500;

  function set(enabled: boolean) {
    const { primary, targets } = selection;
    requested = enabled;
    busy = true;
    if (!enabled) state = undefined;
    const current = ++revision;
    queue = queue.then(async () => {
      if (current !== revision) return;
      try {
        const reply = await unwrap(commands.batchAutoSyncSet(enabled, enabled ? primary ?? null : null, enabled ? targets : null, null));
        if (current === revision) {
          state = reply;
          requested = reply.enabled;
        }
      } catch (error) {
        if (current === revision) {
          state = undefined;
          if (enabled) set(false);
          else requested = false;
          fail(error);
        }
      } finally {
        if (current === revision) busy = false;
      }
    });
  }

  return {
    get state() { return state; },
    get canToggle() { return !busy && canEnable(selection); },
    async resetAfterReload() {
      const current = revision;
      const active = await unwrap(commands.batchAutoSyncGet());
      // The Library starts with no selection, even if the core survived a WebView reload.
      if (current === revision && active.enabled) set(false);
    },
    select(next: AutoSyncSelection) {
      const previous = selection;
      if (previous.folder === next.folder && previous.primary === next.primary
        && previous.targets.length === next.targets.length
        && previous.targets.every((id, index) => id === next.targets[index])) return;
      selection = next;
      if (requested) {
        set(previous.folder === next.folder && canEnable(next));
      }
    },
    toggle() {
      if (!busy && canEnable(selection)) set(!requested);
    },
    stop() {
      if (requested) set(false);
    },
  };
}
