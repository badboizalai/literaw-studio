// Develop catalog, fetched once per app run for each (core apiVersion, source kind).
import type { ParamMeta, SourceKind } from "../../ipc/bindings";
import { loadCatalog } from "../../params/catalog";

// Plain Map on purpose: a reactive one would be written while read inside a caller's $effect.
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const cache = new Map<string, Promise<ParamMeta[]>>();

/** `sessionId` only selects which open session the core is asked through; it must be of `sourceKind`. */
export function loadDevelopCatalog(sessionId: string, sourceKind: SourceKind, apiVersion: string): Promise<ParamMeta[]> {
  const key = `${apiVersion}:${sourceKind}`;
  let pending = cache.get(key);
  if (!pending) {
    pending = loadCatalog(sessionId);
    cache.set(key, pending);
    // Do not keep a failed fetch: the next call retries.
    pending.catch(() => cache.delete(key));
  }
  return pending;
}
