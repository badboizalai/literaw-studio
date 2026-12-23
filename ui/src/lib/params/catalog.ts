import { commands, type ParamMeta } from "../ipc/bindings";
import { unwrap } from "../ipc/client";

// The catalog depends only on the session's source kind, which never changes, so one fetch per session.
const cache = new Map<string, Promise<ParamMeta[]>>();

/** Slider catalog for `sessionId` (REQ-P02-21), fetched once and memoised. */
export function loadCatalog(sessionId: string): Promise<ParamMeta[]> {
  let pending = cache.get(sessionId);
  if (!pending) {
    pending = unwrap(commands.devParamCatalog(sessionId));
    cache.set(sessionId, pending);
    // Do not keep a failed fetch: the next call retries.
    pending.catch(() => cache.delete(sessionId));
  }
  return pending;
}

/** Catalog entry for a JSON Pointer path such as `/exposure/ev`. */
export function findParam(catalog: ParamMeta[], path: string): ParamMeta | undefined {
  return catalog.find((m) => m.path === path);
}
