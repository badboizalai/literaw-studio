// TC-UNIT-SHELL-002, -004, -005: shell store + ModeSwitch (SPEC-U01 T-U01-05).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import ModeSwitch from "../../src/lib/shell/ModeSwitch.svelte";
import { createPanelRegistry, type UiLevel } from "../../src/lib/shell/registry/panels";
import { ipcShellDeps, ShellStore } from "../../src/lib/shell/stores/shell.svelte";

const ipc = vi.hoisted(() => ({
  calls: [] as [string, unknown?][],
  ui: {} as Record<string, unknown>,
  params: {} as Record<string, unknown>,
  emit: null as unknown as (sessionId: string) => void,
}));

vi.mock("../../src/lib/ipc/bindings", () => ({
  commands: new Proxy(
    {},
    {
      get: (_, name: string) => async (arg?: unknown) => {
        ipc.calls.push([name, arg]);
        const data = name === "devGetParams" ? { params: ipc.params } : { ui: ipc.ui };
        return { status: "ok", data };
      },
    },
  ),
  events: {
    devParamsChanged: {
      listen: async (fn: (e: { payload: { sessionId: string } }) => void) => {
        ipc.emit = (sessionId) => fn({ payload: { sessionId } });
        return () => {};
      },
    },
  },
}));

const registry = () => {
  const reg = createPanelRegistry();
  const add = (id: string, minLevel: UiLevel, paramPaths: string[]) =>
    reg.register({
      id,
      module: "edit",
      region: "right",
      minLevel,
      order: 0,
      toolKey: id,
      paramPaths,
      component: async () => ({}),
    });
  add("edit.basic", "basic", ["/tone"]);
  add("edit.curve", "advanced", ["/curve"]);
  add("edit.hsl", "advanced", ["/hsl"]);
  return reg;
};

const editStore = async (level: UiLevel) => {
  ipc.ui = { level, module: "edit" };
  const store = new ShellStore(registry(), ipcShellDeps);
  await store.init();
  return store;
};

const radio = (level: UiLevel) => document.querySelector<HTMLElement>(`[data-level="${level}"]`)!;
const dot = () => document.querySelector<HTMLButtonElement>('[data-help-key="edit.mode.hidden_edits"]');

afterEach(() => {
  cleanup();
  ipc.calls = [];
  ipc.ui = {};
  ipc.params = {};
});

describe("ModeSwitch", () => {
  it("TC-UNIT-SHELL-002 switching modes by click or arrow key only writes settings", async () => {
    const store = await editStore("oneclick");
    render(ModeSwitch, { store });
    ipc.calls = [];
    for (const level of ["basic", "advanced", "oneclick"] as const) {
      await fireEvent.click(radio(level));
      expect(radio(level).getAttribute("aria-checked")).toBe("true");
    }
    await fireEvent.keyDown(radio("oneclick"), { key: "ArrowLeft" });
    expect(store.level).toBe("advanced");
    expect(document.activeElement).toBe(radio("advanced"));
    expect(ipc.calls.map(([name]) => name)).toEqual(Array(4).fill("settingsSet"));
    expect(ipc.calls[0][1]).toEqual({ ui: { level: "basic" } });
  });

  it("TC-UNIT-SHELL-004 counts hidden panels with edits and reveals them without touching params", async () => {
    ipc.params = { curve: { rgb: [[0, 0.1]] }, hsl: { red: { s: 10 } } };
    const store = await editStore("basic");
    await store.watchParams("s1");
    render(ModeSwitch, { store });
    expect(dot()!.textContent).toContain("2");
    expect(dot()!.getAttribute("aria-label")).toContain("2");
    ipc.calls = [];
    await fireEvent.click(dot()!);
    expect(store.level).toBe("advanced");
    expect(dot()).toBeNull();
    expect(ipc.calls).toEqual([["settingsSet", { ui: { level: "advanced" } }]]);
  });

  it("TC-UNIT-SHELL-004 refreshes on params-changed of the watched session only", async () => {
    const store = await editStore("basic");
    await store.watchParams("s1");
    render(ModeSwitch, { store });
    expect(dot()).toBeNull();
    ipc.params = { curve: { rgb: [] } };
    ipc.emit("other");
    await tick();
    expect(store.hiddenEdits).toBe(0);
    ipc.emit("s1");
    await vi.waitFor(() => expect(store.hiddenEdits).toBe(1));
    await store.watchParams(null);
    expect(store.hiddenEdits).toBe(0);
  });

  it("TC-UNIT-SHELL-005 restores level and module, and defaults to basic", async () => {
    const restored = await editStore("advanced");
    expect([restored.level, restored.module]).toEqual(["advanced", "edit"]);
    ipc.ui = { level: "expert" };
    const fresh = new ShellStore(registry(), ipcShellDeps);
    await fresh.init();
    expect([fresh.level, fresh.module]).toEqual(["basic", "library"]);
    await fresh.setModule("retouch");
    expect(ipc.calls.at(-1)).toEqual(["settingsSet", { ui: { module: "retouch" } }]);
  });
});
