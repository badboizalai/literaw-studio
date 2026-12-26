import type { IpcError } from "./bindings";

type Result<T> = { status: "ok"; data: T } | { status: "error"; error: unknown };

export class LiteRawError extends Error {
  constructor(public readonly ipc: IpcError) {
    super(ipc.code);
  }
  get code() {
    return this.ipc.code;
  }
  /** Translate with the locale current at call time (REQ-F04-17). `detail` is never shown. */
  toMessage(t: (key: string, params?: Record<string, string | number | null>) => string): string {
    return t(this.ipc.messageKey, this.ipc.params ?? undefined);
  }
}

/** Unstructured Tauri errors (param deserialize strings) -> E_INVALID_ARG (plan §2.2, CHG-010). */
export function normalizeError(e: unknown): IpcError {
  if (e && typeof e === "object" && "code" in e && "messageKey" in e) return e as IpcError;
  return {
    code: "E_INVALID_ARG",
    messageKey: "common.error.invalid_arg",
    severity: "warning",
    recoverable: true,
    detail: String(e),
  };
}

export async function unwrap<T>(p: Promise<Result<T>>): Promise<T> {
  let r: Result<T>;
  try {
    r = await p;
  } catch (e) {
    throw new LiteRawError(normalizeError(e));
  }
  if (r.status === "ok") return r.data;
  throw new LiteRawError(normalizeError(r.error));
}

/** At most one call per animation frame; the last arguments are always sent (REQ-F04-18). */
export function throttleLatest<A extends unknown[]>(
  fn: (...a: A) => void,
  raf: (cb: () => void) => unknown = (cb) => requestAnimationFrame(cb),
) {
  let pending: A | null = null;
  return (...args: A) => {
    const idle = pending === null;
    pending = args;
    if (!idle) return;
    raf(() => {
      const a = pending as A;
      pending = null;
      fn(...a);
    });
  };
}

/** Drops stale events per session (REQ-F04-07). */
export class VersionGate {
  private current = new Map<string, number>();
  accept(sessionId: string, version: number): boolean {
    if (version < (this.current.get(sessionId) ?? -1)) return false;
    this.current.set(sessionId, version);
    return true;
  }
  reset(sessionId: string, version: number) {
    this.current.set(sessionId, version);
  }
}

/** Handshake (REQ-F04-13). */
export const UI_API_VERSION = "0.29.0"; // shortcut: constant until build-time generation exists
export function apiCompatible(core: string, ui = UI_API_VERSION): boolean {
  const [cMaj, cMin] = core.split(".");
  const [uMaj, uMin] = ui.split(".");
  // pre-1.0: minor must match too
  return cMaj === uMaj && (uMaj !== "0" || cMin === uMin);
}
