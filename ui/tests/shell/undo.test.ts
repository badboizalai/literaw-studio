import { describe, expect, it, vi } from "vitest";
import type { DevParamsChanged, HistoryStepResult_Serialize } from "../../src/lib/ipc/bindings";
import { createPanelRegistry, type ModuleId } from "../../src/lib/shell/registry/panels";
import { createShortcutRegistry, type DispatchContext } from "../../src/lib/shell/registry/shortcuts";
import { ShellStore, type ShellDeps } from "../../src/lib/shell/stores/shell.svelte";
import {
  createUndoRouter,
  registerUndoActions,
  type LibraryUndo,
  type UndoIpc,
} from "../../src/lib/shell/actions/undo";

const key = (code: string, init: KeyboardEventInit = {}) =>
  new KeyboardEvent("keydown", { code, cancelable: true, ...init });

const ctxFor = (module: ModuleId, inTextInput = false): DispatchContext => ({
  module,
  inTextInput,
  composing: false,
});

// TC-UNIT-SHELL-009: định tuyến Undo/Redo toàn cục (AC-U01-11, REQ-U01-13).
describe("TC-UNIT-SHELL-009 định tuyến Undo/Redo toàn cục", () => {
  it("edit: Ctrl+Z x2, Ctrl+Y, Ctrl+Shift+Z gọi đúng dev_undo/dev_redo với sessionId", async () => {
    const calls: string[] = [];
    let version = 3;
    const ipc: UndoIpc = {
      devUndo: vi.fn(async (sessionId: string): Promise<HistoryStepResult_Serialize> => {
        calls.push(`dev_undo:${sessionId}`);
        version -= 1;
        return { paramsVersion: version, labelKey: "edit.basic.exposure" };
      }),
      devRedo: vi.fn(async (sessionId: string): Promise<HistoryStepResult_Serialize> => {
        calls.push(`dev_redo:${sessionId}`);
        version += 1;
        return { paramsVersion: version, labelKey: "edit.basic.exposure" };
      }),
    };
    const libraryUndo: LibraryUndo = { undo: vi.fn(), redo: vi.fn() };
    const router = createUndoRouter({
      getModule: () => "edit",
      getSessionId: () => "sess-42",
      libraryUndo,
      ipc,
    });

    const reg = createShortcutRegistry((k) => k);
    registerUndoActions(reg, router);

    // DEC-041: phím đầu tiên của edit.redo là Ctrl+KeyY
    const redoSpec = reg.list("vi").find((a) => a.actionId === "edit.redo");
    expect(redoSpec?.keys[0]).toBe("Ctrl+KeyY");

    const editCtx = ctxFor("edit");
    expect(reg.dispatch(key("KeyZ", { ctrlKey: true }), editCtx)).toBe(true);
    expect(reg.dispatch(key("KeyZ", { ctrlKey: true }), editCtx)).toBe(true);
    expect(reg.dispatch(key("KeyY", { ctrlKey: true }), editCtx)).toBe(true);
    expect(reg.dispatch(key("KeyZ", { ctrlKey: true, shiftKey: true }), editCtx)).toBe(true);
    await Promise.resolve();

    expect(calls).toEqual([
      "dev_undo:sess-42",
      "dev_undo:sess-42",
      "dev_redo:sess-42",
      "dev_redo:sess-42",
    ]);
    expect(libraryUndo.undo).not.toHaveBeenCalled();
    expect(libraryUndo.redo).not.toHaveBeenCalled();
  });

  it.each<ModuleId>(["retouch", "effects"])(
    "module %s định tuyến tới dev_undo/dev_redo",
    async (mod) => {
      const ipc: UndoIpc = {
        devUndo: vi.fn(async () => ({ paramsVersion: 1, labelKey: "retouch.skin" })),
        devRedo: vi.fn(async () => ({ paramsVersion: 2, labelKey: "retouch.skin" })),
      };
      const router = createUndoRouter({
        getModule: () => mod,
        getSessionId: () => "sess-9",
        ipc,
      });

      const u = await router.undo();
      const r = await router.redo();
      expect(u).toEqual({ kind: "dev", result: { paramsVersion: 1, labelKey: "retouch.skin" } });
      expect(r).toEqual({ kind: "dev", result: { paramsVersion: 2, labelKey: "retouch.skin" } });
      expect(ipc.devUndo).toHaveBeenCalledWith("sess-9");
      expect(ipc.devRedo).toHaveBeenCalledWith("sess-9");
    },
  );

  it("library: Ctrl+Z / Ctrl+Y gọi libraryUndo, không gọi dev_undo/dev_redo", async () => {
    const ipc: UndoIpc = {
      devUndo: vi.fn(),
      devRedo: vi.fn(),
    };
    const libraryUndo: LibraryUndo = {
      undo: vi.fn(() => true),
      redo: vi.fn(() => true),
    };
    const router = createUndoRouter({
      getModule: () => "library",
      getSessionId: () => "sess-42",
      libraryUndo,
      ipc,
    });
    const reg = createShortcutRegistry((k) => k);
    registerUndoActions(reg, router);

    const libCtx = ctxFor("library");
    expect(reg.dispatch(key("KeyZ", { ctrlKey: true }), libCtx)).toBe(true);
    expect(reg.dispatch(key("KeyY", { ctrlKey: true }), libCtx)).toBe(true);
    await Promise.resolve();

    expect(libraryUndo.undo).toHaveBeenCalledTimes(1);
    expect(libraryUndo.redo).toHaveBeenCalledTimes(1);
    expect(ipc.devUndo).not.toHaveBeenCalled();
    expect(ipc.devRedo).not.toHaveBeenCalled();
  });

  it("không có gì để hoàn tác / không có session / module export / thiếu libraryUndo → no-op không lỗi", async () => {
    const ipc: UndoIpc = {
      devUndo: vi.fn(async () => ({ paramsVersion: 0, labelKey: null })),
      devRedo: vi.fn(async () => ({ paramsVersion: 0, labelKey: null })),
    };
    const onHistoryStep = vi.fn();

    // 1. dev_undo trả labelKey: null → noop, không gọi onHistoryStep
    const emptyDev = createUndoRouter({
      getModule: () => "edit",
      getSessionId: () => "sess-1",
      ipc,
      onHistoryStep,
    });
    expect(await emptyDev.undo()).toEqual({ kind: "noop" });
    expect(await emptyDev.redo()).toEqual({ kind: "noop" });
    expect(onHistoryStep).not.toHaveBeenCalled();

    // 2. sessionId = null → noop, không gọi IPC
    const noSession = createUndoRouter({
      getModule: () => "edit",
      getSessionId: () => null,
      ipc,
    });
    expect(await noSession.undo()).toEqual({ kind: "noop" });
    expect(await noSession.redo()).toEqual({ kind: "noop" });
    expect(ipc.devUndo).toHaveBeenCalledTimes(1);

    // 3. module export → noop
    const exportMod = createUndoRouter({
      getModule: () => "export",
      getSessionId: () => "sess-1",
      ipc,
    });
    expect(await exportMod.undo()).toEqual({ kind: "noop" });

    // 4. library không có libraryUndo → noop
    const noLib = createUndoRouter({
      getModule: () => "library",
      getSessionId: () => null,
      ipc,
    });
    expect(await noLib.undo()).toEqual({ kind: "noop" });
  });

  it("trong ô nhập liệu: Ctrl+Z không bị shell chặn (REQ-U01-11, -13)", () => {
    const ipc: UndoIpc = { devUndo: vi.fn(), devRedo: vi.fn() };
    const router = createUndoRouter({
      getModule: () => "edit",
      getSessionId: () => "sess-1",
      ipc,
    });
    const reg = createShortcutRegistry((k) => k);
    registerUndoActions(reg, router);

    const e = key("KeyZ", { ctrlKey: true });
    expect(reg.dispatch(e, ctxFor("edit", true))).toBe(false);
    expect(e.defaultPrevented).toBe(false);
    expect(ipc.devUndo).not.toHaveBeenCalled();
  });
});

// TC-UNIT-UI-004: đồng bộ store với mock IPC khi undo/redo thay đổi params.
describe("TC-UNIT-UI-004 đồng bộ ShellStore với mock IPC qua undo/redo", () => {
  it("undo xóa chỉnh sửa ẩn và redo khôi phục lại, ShellStore.hiddenEdits cập nhật đúng", async () => {
    const panelReg = createPanelRegistry();
    panelReg.register({
      id: "curve",
      module: "edit",
      region: "right",
      minLevel: "advanced",
      order: 1,
      toolKey: "edit.curve",
      paramPaths: ["/curve"],
      component: () => Promise.resolve(null),
    });

    const history: Record<string, unknown>[] = [{}, { curve: { rgb: [0, 1] } }];
    let head = 1;
    let paramsListener: ((e: DevParamsChanged) => void) | null = null;

    const shellDeps: ShellDeps = {
      load: async () => ({ level: "basic", module: "edit" }),
      save: async () => ({}),
      getParams: async () => ({ params: history[head] }),
      onParamsChanged: async (handler) => {
        paramsListener = handler;
        return () => {
          paramsListener = null;
        };
      },
    };

    const store = new ShellStore(panelReg, shellDeps);
    await store.init();
    const unlisten = await store.watchParams("sess-sync");
    expect(store.hiddenEdits).toBe(1);

    const ipc: UndoIpc = {
      devUndo: async (sessionId) => {
        if (head === 0) return { paramsVersion: head, labelKey: null };
        head -= 1;
        paramsListener?.({ sessionId, version: head, source: "undo" });
        return { paramsVersion: head, labelKey: "edit.curve" };
      },
      devRedo: async (sessionId) => {
        if (head >= history.length - 1) return { paramsVersion: head, labelKey: null };
        head += 1;
        paramsListener?.({ sessionId, version: head, source: "redo" });
        return { paramsVersion: head, labelKey: "edit.curve" };
      },
    };

    const steps: HistoryStepResult_Serialize[] = [];
    const router = createUndoRouter({
      getModule: () => store.module,
      getSessionId: () => "sess-sync",
      ipc,
      onHistoryStep: (r) => steps.push(r),
    });

    await router.undo();
    await Promise.resolve();
    expect(store.hiddenEdits).toBe(0);
    expect(steps).toEqual([{ paramsVersion: 0, labelKey: "edit.curve" }]);

    await router.redo();
    await Promise.resolve();
    expect(store.hiddenEdits).toBe(1);
    expect(steps).toEqual([
      { paramsVersion: 0, labelKey: "edit.curve" },
      { paramsVersion: 1, labelKey: "edit.curve" },
    ]);

    unlisten();
  });
});
