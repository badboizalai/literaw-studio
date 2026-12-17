// PHÁC THẢO — SPEC-F04. Phần "@generated" do tauri-specta sinh (ui/src/lib/ipc/bindings.ts);
// phần "client" viết tay ở ui/src/lib/ipc/client.ts. Không sửa tay phần generated.

// ───────────── @generated (minh họa hình dạng đầu ra tauri-specta) ─────────────
export type ErrorCode =
  | "E_UNKNOWN" | "E_CANCELLED" | "E_INVALID_ARG" | "E_NOT_FOUND" | "E_PERMISSION"
  | "E_DECODE_UNSUPPORTED_CAMERA" | "E_DECODE_CORRUPT" | "E_DECODE_LIMIT"
  | "E_GPU_UNAVAILABLE" | "E_GPU_DEVICE_LOST" | "E_OOM"
  | "E_MODEL_REQUIRED" | "E_MODEL_INTEGRITY" | "E_MODEL_DOWNLOAD" | "E_AI_FAILED" | "E_NO_FACE"
  | "E_SIDECAR_NEWER" | "E_SIDECAR_CORRUPT" | "E_SIDECAR_LOCKED" | "E_SIDECAR_WRITE"
  | "E_PRESET_INVALID" | "E_EXPORT_DISK" | "E_LICENSE_INVALID" | "E_LICENSE_EXPIRED"
  | "E_UPDATE_SIGNATURE" | "E_NETWORK_OFF" | "E_API_VERSION";
export type Severity = "info" | "warning" | "error" | "fatal";
export type ParamValue = string | number;
export type IpcError = {
  code: ErrorCode; messageKey: string; params?: { [key in string]: ParamValue };
  severity: Severity; recoverable: boolean; detail?: string;
};
export type Result<T, E> = { status: "ok"; data: T } | { status: "error"; error: E };
export type ParamsVersion = { paramsVersion: number };
export type JobId = string;
export type JobKind = "export.single" | "export.batch" | "batch.sync" | "batch.match" | "batch.autosync" | "batch.face_group" | "scan" | "ai" | "download" | "thumbnail" | "gpu.switch" | "cache.scan" | "cache.clear" | "paths.move";
export type JobState = "queued" | "running" | "paused" | "done" | "failed" | "cancelled";
export type JobPaused = { jobId: JobId; reason: "user" | "disk" | "permission" | "conflict" };
export type JobProgress = { jobId: JobId; kind: JobKind; done: number; total: number; etaS: number | null; current: string | null };
export type JobFailed = { jobId: JobId; error: IpcError; imageId: string | null };
export type DevParamsChanged = { sessionId: string; version: number; source: "ui" | "undo" | "redo" | "preset" | "auto" | "snapshot" | "reset" };

export const commands = {
  async appPing(): Promise<Result<null, IpcError>> { /* TAURI_INVOKE("app_ping") */ return null as any; },
  async appGetInfo(): Promise<Result<AppInfo, IpcError>> { return null as any; },
  async jobCancel(jobId: JobId): Promise<Result<null, IpcError>> { return null as any; },
  // … mọi command đăng ký trong collect_commands!
};
export const events = {
  jobProgress: { listen: (cb: (e: { payload: JobProgress }) => void) => Promise.resolve(() => {}) },
  // … mọi event trong collect_events!
};
export type AppInfo = { version: string; apiVersion: string; build: string; os: string;
  gpu: { name: string; vendor: string; backend: string; vramMb: number; f16: boolean } | null;
  aiProviders: string[]; cpuCores: number; ramMb: number };

// ───────────── client.ts (viết tay) ─────────────
// import { commands, type IpcError, type Result } from "./bindings";
// import { t } from "$lib/i18n";   // SPEC-F05

export class LiteRawError extends Error {
  constructor(public readonly ipc: IpcError) { super(ipc.code); }
  get code() { return this.ipc.code; }
  /** Dịch theo locale hiện hành tại thời điểm gọi (REQ-F04-17). detail KHÔNG hiển thị. */
  toMessage(t: (key: string, params?: Record<string, string | number>) => string): string {
    return t(this.ipc.messageKey, this.ipc.params);
  }
}

/** Lỗi không cấu trúc từ Tauri (deserialize tham số) -> E_INVALID_ARG (plan §2.2). */
export function normalizeError(e: unknown): IpcError {
  if (e && typeof e === "object" && "code" in e && "messageKey" in e) return e as IpcError;
  return { code: "E_INVALID_ARG", messageKey: "common.error.invalid_arg", severity: "warning",
           recoverable: true, detail: String(e) };
}

export async function unwrap<T>(p: Promise<Result<T, IpcError>>): Promise<T> {
  let r: Result<T, IpcError>;
  try { r = await p; } catch (e) { throw new LiteRawError(normalizeError(e)); }
  if (r.status === "ok") return r.data;
  throw new LiteRawError(r.error);
}

/** Gửi tối đa 1 lần / animation frame, luôn gửi giá trị cuối (REQ-F04-18). */
export function throttleLatest<A extends unknown[]>(fn: (...a: A) => void,
    raf: (cb: () => void) => number = requestAnimationFrame) {
  let pending: A | null = null; let scheduled = false;
  return (...args: A) => {
    pending = args;
    if (scheduled) return;
    scheduled = true;
    raf(() => { scheduled = false; const a = pending!; pending = null; fn(...a); });
  };
}

/** Bỏ event cũ theo version per session (REQ-F04-07). */
export class VersionGate {
  private current = new Map<string, number>();
  accept(sessionId: string, version: number): boolean {
    const cur = this.current.get(sessionId) ?? -1;
    if (version < cur) return false;
    this.current.set(sessionId, version); return true;
  }
  reset(sessionId: string, version: number) { this.current.set(sessionId, version); }
}

/** Handshake (REQ-F04-13). */
export const UI_API_VERSION = "0.1.0"; // thay bằng hằng sinh lúc build
export function apiCompatible(core: string, ui = UI_API_VERSION): boolean {
  const maj = (v: string) => Number(v.split(".")[0]);
  // pre-1.0: so cả minor
  if (maj(ui) === 0 || maj(core) === 0) return ui.split(".").slice(0, 2).join(".") === core.split(".").slice(0, 2).join(".");
  return maj(core) === maj(ui);
}

// mock.ts cho Vitest: mockInvoke(table: Record<cmd, (args)=>Result>) thay window.__TAURI_INTERNALS__.invoke
