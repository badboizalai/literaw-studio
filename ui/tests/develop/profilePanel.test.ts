// TC-UNIT-DEVUI-017: Profile/LUT panel: import by drop or button, errors keep the old LUT (REQ-U03-26).
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

const bus = vi.hoisted(() => ({ handlers: new Map<string, Set<(e: { payload: unknown }) => void>>() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (e: { payload: unknown }) => void) => {
    const set = bus.handlers.get(name) ?? new Set();
    bus.handlers.set(name, set.add(handler));
    return () => set.delete(handler);
  },
  once: async () => () => {},
  emit: async () => {},
}));

import ProfilePanel from "../../src/lib/develop/panels/ProfilePanel.svelte";
import { ParamCommitter } from "../../src/lib/develop/params/commit";
import { DevelopParamStore } from "../../src/lib/develop/params/paramStore.svelte";
import { helpController } from "../../src/lib/help/help.action";
import { helpRegistry } from "../../src/lib/help/registry.svelte";
import { t, tTool } from "../../src/lib/i18n";
import type { ParamMeta } from "../../src/lib/ipc/bindings";
import { ipcError, mockInvoke } from "../../src/lib/ipc/mock";
import { watchOpenPaths } from "../../src/lib/shell/openPaths";
import rawJson from "../fixtures/param_catalog.raw.json";

const catalog = rawJson as unknown as ParamMeta[];
const record = (id: string, name: string) => ({ id, name, kind: "lut3d", builtin: false });
let calls: [string, Record<string, unknown> | undefined][] = [];
const sent = (cmd: string) => calls.filter(([c]) => c === cmd).map(([, a]) => a);

function setup() {
  calls = [];
  const luts = [record("u_old", "old")];
  const add = (name: string) => {
    const path = name.endsWith(".png") ? "hald" : "lut";
    if (name.includes("broken"))
      throw { ...ipcError("E_INVALID_ARG", "common.error.invalid_arg"), params: { path } };
    const made = record("u_new", name);
    luts.push(made);
    return made;
  };
  const handler = (cmd: string, result: (a?: Record<string, unknown>) => unknown) => (a?: Record<string, unknown>) => {
    calls.push([cmd, a]);
    return result(a);
  };
  mockInvoke({
    dev_set_params: handler("dev_set_params", () => ({ paramsVersion: 1 })),
    dev_list_profiles: handler("dev_list_profiles", () => [
      { id: "vn_neutral", nameKey: "edit.profile.name.vn_neutral", displayName: null, source: "builtin", cameraMatch: true },
      { id: "dcp:x", nameKey: null, displayName: "My DCP", source: "dcp", cameraMatch: true },
    ]),
    look_list: handler("look_list", () => [...luts]),
    look_import_lut: handler("look_import_lut", (a) => add(String(a?.path))),
    look_import_lut_bytes: handler("look_import_lut_bytes", (a) => add(String(a?.name))),
    lib_open_path: handler("lib_open_path", () => ({ folderId: "f", imageId: null })),
  });
  const store = new DevelopParamStore("s1", catalog);
  const committer = new ParamCommitter(store, (cb) => queueMicrotask(cb));
  return { catalog, store, committer };
}

async function drop(el: Element, path: string) {
  document.elementFromPoint = () => el;
  await waitFor(() => expect(bus.handlers.get("tauri://drag-drop")?.size).toBeGreaterThan(0));
  for (const h of bus.handlers.get("tauri://drag-drop")!) h({ payload: { paths: [path], position: { x: 1, y: 1 } } });
}

const select = (view: { getByRole: ReturnType<typeof render>["getByRole"] }, key: Parameters<typeof tTool>[0]) =>
  view.getByRole("combobox", { name: tTool(key, "label") }) as HTMLSelectElement;

afterEach(() => {
  cleanup();
  helpController.close();
});

describe("ProfilePanel", () => {
  it("lists profiles and LUTs and patches the choice", async () => {
    const view = render(ProfilePanel, setup());
    const profile = select(view, "edit.profile.camera");
    await waitFor(() => expect(profile.options).toHaveLength(2));
    expect(profile.options[0].textContent).toBe(tTool("edit.profile.name_vn_neutral", "label"));
    await fireEvent.change(profile, { target: { value: "dcp:x" } });
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(1));
    expect(sent("dev_set_params")[0]!.patch).toEqual({ profile: { id: "dcp:x" } });
    expect(helpRegistry.snapshot().interactiveWithoutKey).toEqual([]);
    expect([...helpRegistry.missing("vi"), ...helpRegistry.missing("en")]).toEqual([]);
  });

  it("TC-UNIT-DEVUI-017 a dropped .cube is imported and selected", async () => {
    const view = render(ProfilePanel, setup());
    const lut = select(view, "edit.profile.lut");
    await drop(lut, "D:\\film.cube");
    await waitFor(() => expect(lut.value).toBe("u_new"));
    expect(sent("look_import_lut")).toEqual([{ path: "D:\\film.cube", inputSpace: null }]);
    expect(sent("dev_set_params")[0]!.patch).toEqual({ look: { lut_id: "u_new" } });
  });

  it("TC-UNIT-DEVUI-017 a broken .cube or Hald says which and keeps the old LUT", async () => {
    const p = setup();
    p.committer.push("/look/lut_id", "u_old");
    const view = render(ProfilePanel, p);
    const lut = select(view, "edit.profile.lut");
    await waitFor(() => expect(lut.value).toBe("u_old"));
    await drop(lut, "broken.cube");
    await waitFor(() => expect(view.getByRole("alert").textContent).toBe(t("common.error.lut_invalid")));
    await drop(lut, "broken.png");
    await waitFor(() => expect(view.getByRole("alert").textContent).toBe(t("common.error.hald_invalid")));
    expect(lut.value).toBe("u_old");
    expect(sent("dev_set_params")).toHaveLength(1);
  });

  it("TC-UNIT-DEVUI-017 the import button sends the file bytes", async () => {
    const view = render(ProfilePanel, setup());
    const input = view.container.querySelector<HTMLInputElement>('input[type="file"]')!;
    const file = new File([new Uint8Array([1, 2, 3])], "film.cube");
    await fireEvent.change(input, { target: { files: [file] } });
    await waitFor(() => expect(sent("look_import_lut_bytes")).toHaveLength(1));
    expect(sent("look_import_lut_bytes")[0]).toEqual({ bytes: [1, 2, 3], name: "film.cube", inputSpace: null });
    await waitFor(() => expect(select(view, "edit.profile.lut").value).toBe("u_new"));
  });

  it("a drop on the panel is not also opened as a photo; elsewhere it still is", async () => {
    const view = render(ProfilePanel, setup());
    const stop = watchOpenPaths(() => {});
    await drop(select(view, "edit.profile.lut"), "hald.png");
    await new Promise((r) => setTimeout(r));
    expect(sent("lib_open_path")).toEqual([]);
    await drop(document.body, "hald.png");
    await waitFor(() => expect(sent("lib_open_path")).toHaveLength(1));
    stop();
  });
});
