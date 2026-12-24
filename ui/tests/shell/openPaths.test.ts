// TC-UNIT-SHELL-014: what a dropped or command-line path opens, and the unsupported toast.
import { beforeEach, describe, expect, it, vi } from "vitest";

const bus = vi.hoisted(() => ({
  handlers: new Map<string, (event: { payload: unknown }) => void>(),
  emitted: [] as string[],
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    bus.handlers.set(name, handler);
    return () => bus.handlers.delete(name);
  },
  once: async () => () => {},
  emit: async (name: string) => void bus.emitted.push(name),
}));

import { ipcError, mockInvoke } from "../../src/lib/ipc/mock";
import { toasts } from "../../src/lib/shell/hosts/ToastHost.svelte";
import { openPaths, watchOpenPaths } from "../../src/lib/shell/openPaths";

const unsupported = { ...ipcError("E_INVALID_ARG", "common.error.invalid_arg"), params: { reason: "unsupported_file" } };
const opened: string[] = [];
const show = vi.spyOn(toasts, "show");

beforeEach(() => {
  opened.length = 0;
  bus.emitted.length = 0;
  show.mockClear();
  mockInvoke({
    lib_open_path: (args) => {
      const path = String(args?.path);
      opened.push(path);
      if (path.endsWith(".docx")) throw unsupported;
      if (path.endsWith(".gone")) throw ipcError("E_NOT_FOUND", "common.error.not_found");
      return { folderId: "f", imageId: path.endsWith(".ARW") ? "i" : null };
    },
  });
});

describe("openPaths", () => {
  it("opens a folder in the library and an image in edit", async () => {
    expect(await openPaths(["D:\\Ảnh cưới"])).toBe("library");
    expect(await openPaths(["D:\\IMG_0001.ARW"])).toBe("edit");
    expect(show).not.toHaveBeenCalled();
  });

  it("toasts an unsupported file", async () => {
    expect(await openPaths(["notes.docx"])).toBe("unsupported");
    expect(show).toHaveBeenCalledExactlyOnceWith({ messageKey: "common.shell.drop.unsupported", severity: "warning" });
  });

  it("skips past what it cannot open to the first path it can", async () => {
    expect(await openPaths(["notes.docx", "a.ARW", "b.ARW"])).toBe("edit");
    expect(opened).toEqual(["notes.docx", "a.ARW"]);
    expect(show).not.toHaveBeenCalled();
  });

  it("reports other errors as they are", async () => {
    expect(await openPaths(["x.gone"])).toBe("unsupported");
    expect(show).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ messageKey: "common.error.not_found" }),
    );
  });

  it("handles drops and host events, then tells the host it is listening", async () => {
    const to: string[] = [];
    const stop = watchOpenPaths((module) => to.push(module));
    await vi.waitFor(() => expect(bus.emitted).toEqual(["app://open-paths-ready"]));
    bus.handlers.get("app://open-paths")!({ payload: { paths: ["dir"] } });
    bus.handlers.get("tauri://drag-drop")!({ payload: { paths: ["a.ARW"] } });
    bus.handlers.get("tauri://drag-drop")!({ payload: { paths: ["notes.docx"] } });
    await vi.waitFor(() => expect(show).toHaveBeenCalled());
    expect(to).toEqual(["library", "edit"]);
    stop();
    await vi.waitFor(() => expect(bus.handlers.size).toBe(0));
  });
});
