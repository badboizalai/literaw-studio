// Định tuyến Undo/Redo toàn cục (SPEC-U01 REQ-U01-13, AC-U01-11, DEC-041).
import { commands, type HistoryStepResult_Serialize } from "../../ipc/bindings";
import { unwrap } from "../../ipc/client";
import type { ModuleId } from "../registry/panels";
import { DEFAULT_SHORTCUTS, type ShortcutAction } from "../registry/shortcuts";

const DEV_MODULES: ReadonlySet<ModuleId> = new Set(["edit", "retouch", "effects"]);

/** Giao diện hoàn tác của module Thư viện (do SPEC-U02 cung cấp). */
export interface LibraryUndo {
  undo(): Promise<boolean | void> | boolean | void;
  redo(): Promise<boolean | void> | boolean | void;
}

export interface UndoIpc {
  devUndo(sessionId: string): Promise<HistoryStepResult_Serialize>;
  devRedo(sessionId: string): Promise<HistoryStepResult_Serialize>;
}

export const ipcUndoDeps: UndoIpc = {
  devUndo: (sessionId) => unwrap(commands.devUndo(sessionId)),
  devRedo: (sessionId) => unwrap(commands.devRedo(sessionId)),
};

export interface UndoContext {
  getModule(): ModuleId;
  getSessionId(): string | null;
  libraryUndo?: LibraryUndo;
  ipc?: UndoIpc;
  onHistoryStep?: (result: HistoryStepResult_Serialize) => void;
}

export type UndoOutcome =
  | { kind: "dev"; result: HistoryStepResult_Serialize }
  | { kind: "library"; applied: boolean }
  | { kind: "noop" };

export interface UndoRouter {
  undo(): Promise<UndoOutcome>;
  redo(): Promise<UndoOutcome>;
}

export function createUndoRouter(ctx: UndoContext): UndoRouter {
  const ipc = ctx.ipc ?? ipcUndoDeps;

  const step = async (dir: "undo" | "redo"): Promise<UndoOutcome> => {
    const mod = ctx.getModule();
    if (mod === "library") {
      if (!ctx.libraryUndo) return { kind: "noop" };
      const res = await ctx.libraryUndo[dir]();
      return { kind: "library", applied: res !== false };
    }
    if (DEV_MODULES.has(mod)) {
      const sessionId = ctx.getSessionId();
      if (!sessionId) return { kind: "noop" };
      const result = dir === "undo" ? await ipc.devUndo(sessionId) : await ipc.devRedo(sessionId);
      if (result.labelKey == null) return { kind: "noop" };
      ctx.onHistoryStep?.(result);
      return { kind: "dev", result };
    }
    return { kind: "noop" };
  };

  return {
    undo: () => step("undo"),
    redo: () => step("redo"),
  };
}

/** Đăng ký cặp hành động `edit.undo` và `edit.redo` vào ShortcutRegistry từ bảng mặc định. */
export function registerUndoActions(
  registry: { register(action: ShortcutAction): void },
  router: UndoRouter,
): void {
  for (const [actionId, run] of [
    ["edit.undo", () => router.undo().then(() => undefined)],
    ["edit.redo", () => router.redo().then(() => undefined)],
  ] as const) {
    const spec = DEFAULT_SHORTCUTS.find((s) => s.actionId === actionId);
    if (!spec) throw new Error(`missing default shortcut spec: ${actionId}`);
    registry.register({ ...spec, run });
  }
}
