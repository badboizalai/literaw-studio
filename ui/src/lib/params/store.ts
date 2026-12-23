import { writable } from "svelte/store";
import { commands, type GetParamsResp } from "../ipc/bindings";
import { unwrap } from "../ipc/client";

export type ParamState = { sessionId: string; paramsVersion: number; params: GetParamsResp["params"] };

/**
 * Params of one session, keyed by `paramsVersion` (REQ-F04-07): a snapshot with a version
 * not newer than the held one is stale (out-of-order event or reply) and is dropped.
 */
export function createParamStore(sessionId: string) {
  const { subscribe, set } = writable<ParamState | null>(null);
  let held = -1;

  /** Returns `false` and changes nothing when the snapshot is stale. */
  function apply(paramsVersion: number, params: GetParamsResp["params"]): boolean {
    if (paramsVersion <= held) return false;
    held = paramsVersion;
    set({ sessionId, paramsVersion, params });
    return true;
  }

  async function refresh(): Promise<void> {
    const r = await unwrap(commands.devGetParams(sessionId));
    apply(r.paramsVersion, r.params);
  }

  return { subscribe, apply, refresh };
}
