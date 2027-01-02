import { commands, events, type DuplicatePolicy, type IpcError_Serialize } from "../ipc/bindings";
import { LiteRawError, unwrap } from "../ipc/client";

export const PACK_FILE = /\.literaw-pack$/i;
export const PRESET_FILE = /\.literaw-preset\.json$/i;
export const XMP_FILE = /\.(xmp|lrtemplate|dcpx?)$/i;

type Drop = { paths: string[]; position?: { x: number; y: number } };

/** Preset files dropped here are imported instead of opened as photos. */
export function presetDropZone({ paths, position }: Drop): Element | null {
  if (!position || !paths.some((p) => PACK_FILE.test(p) || PRESET_FILE.test(p) || XMP_FILE.test(p))) return null;
  const at = document.elementFromPoint?.(position.x / devicePixelRatio, position.y / devicePixelRatio);
  return at?.closest('[data-drop="preset"]') ?? null;
}

export async function importXmpBatch(
  paths: string[],
  policy: DuplicatePolicy,
  started: (id: string) => void,
  progress: (done: number, total: number) => void,
) {
  let id: string | undefined;
  const completed = new Map<string, IpcError_Serialize | undefined>();
  let finish: (error?: IpcError_Serialize) => void = () => {};
  const terminal = new Promise<IpcError_Serialize | undefined>((resolve) => { finish = resolve; });
  function end(jobId: string, error?: IpcError_Serialize) {
    if (id === undefined) completed.set(jobId, error);
    else if (id === jobId) finish(error);
  }

  // A tiny batch can finish before its IPC reply arrives.
  const listeners = [
    events.jobDone.listen(({ payload }) => end(payload.jobId)),
    events.jobCancelled.listen(({ payload }) => end(payload.jobId)),
    events.jobFailed.listen(({ payload }) => end(payload.jobId, payload.error)),
    events.jobProgress.listen(({ payload }) => {
      if (payload.jobId === id) progress(payload.done, payload.total);
    }),
  ];
  try {
    await Promise.all(listeners);
    id = await unwrap(commands.presetImportXmpBatch(paths, policy));
    started(id);
    if (completed.has(id)) finish(completed.get(id));
    const error = await terminal;
    if (error) throw new LiteRawError(error);
    return await unwrap(commands.presetImportXmpBatchResult(id));
  } finally {
    for (const listener of await Promise.allSettled(listeners)) {
      if (listener.status === "fulfilled") listener.value();
    }
  }
}
