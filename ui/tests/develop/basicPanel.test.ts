// TC-UNIT-DEVUI-010, -017: Basic and Color panels: reset, reset all, auto tone, WB (REQ-U03-12, -13, -25).
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, describe, expect, it, vi } from "vitest";
import BasicPanel from "../../src/lib/develop/panels/BasicPanel.svelte";
import ColorPanel from "../../src/lib/develop/panels/ColorPanel.svelte";
import { autoTone, registerDevelopPanels } from "../../src/lib/develop/panels/register";
import { ParamCommitter } from "../../src/lib/develop/params/commit";
import { DevelopParamStore } from "../../src/lib/develop/params/paramStore.svelte";
import { helpController } from "../../src/lib/help/help.action";
import { helpRegistry } from "../../src/lib/help/registry.svelte";
import { tTool } from "../../src/lib/i18n";
import type { ParamMeta } from "../../src/lib/ipc/bindings";
import { mockInvoke } from "../../src/lib/ipc/mock";
import { dialogs } from "../../src/lib/shell/hosts/DialogHost.svelte";
import { createPanelRegistry } from "../../src/lib/shell/registry/panels";
import rawJson from "../fixtures/param_catalog.raw.json";

const catalog = rawJson as unknown as ParamMeta[];
let calls: [string, Record<string, unknown> | undefined][] = [];

function setup() {
  calls = [];
  const record = (cmd: string, result: unknown) => (args?: Record<string, unknown>) => {
    calls.push([cmd, args]);
    return result;
  };
  mockInvoke({
    dev_set_params: record("dev_set_params", { paramsVersion: 1 }),
    dev_reset_params: record("dev_reset_params", { paramsVersion: 2 }),
    dev_auto_tone: record("dev_auto_tone", { exposure: { ev: 0.5 }, tone: { contrast: 12 } }),
    dev_wb_info: record("dev_wb_info", { asShot: { tempK: 4321.4, tint: 7.2 }, asShotValid: true, auto: null }),
  });
  const store = new DevelopParamStore("s1", catalog);
  const committer = new ParamCommitter(store, (cb) => queueMicrotask(cb));
  return { catalog, store, committer };
}
const sent = (cmd: string) => calls.filter(([c]) => c === cmd).map(([, a]) => a);
const label = (key: Parameters<typeof tTool>[0]) => tTool(key, "label");

afterEach(() => {
  cleanup();
  helpController.close();
  vi.restoreAllMocks();
});

describe("BasicPanel", () => {
  it("TC-UNIT-DEVUI-010 panel reset is one patch over resetSections, other sections stay", async () => {
    const p = setup();
    p.committer.push("/tone/contrast", 20);
    p.committer.push("/hsl/red/s", 30);
    const view = render(BasicPanel, p);
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(2));
    await fireEvent.click(view.getByRole("button", { name: label("edit.panel.reset") }));
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(3));
    expect(sent("dev_set_params")[2]).toMatchObject({ label: "reset" });
    expect(sent("dev_set_params")[2]!.patch).toEqual({ wb: null, exposure: null, tone: null, presence: null });
    expect(p.store.get("/tone/contrast")).toBe(0);
    expect(p.store.get("/hsl/red/s")).toBe(30);
  });

  it("TC-UNIT-DEVUI-010 reset all asks first; only yes calls the core with scope all", async () => {
    const confirm = vi.spyOn(dialogs, "confirm").mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    const view = render(BasicPanel, setup());
    const button = view.getByRole("button", { name: label("edit.panel.reset_all") });
    await fireEvent.click(button);
    await new Promise((r) => setTimeout(r));
    expect(sent("dev_reset_params")).toEqual([]);
    await fireEvent.click(button);
    await waitFor(() => expect(sent("dev_reset_params")).toHaveLength(1));
    expect(sent("dev_reset_params")[0]).toMatchObject({ sessionId: "s1", scope: "all" });
    expect(confirm.mock.calls[0][0].titleKey).toBe("common.dialog.confirm_reset.title");
  });

  it("TC-UNIT-DEVUI-017 Auto is one dev_auto_tone without WB and one patch labelled auto", async () => {
    const p = setup();
    const view = render(BasicPanel, p);
    await fireEvent.click(view.getByRole("button", { name: label("edit.basic.auto") }));
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(1));
    expect(sent("dev_auto_tone")).toEqual([{ sessionId: "s1", includeWb: false }]);
    expect(sent("dev_set_params")[0]).toMatchObject({ label: "auto", coalesceKey: null });
    expect(sent("dev_set_params")[0]!.patch).toEqual({ exposure: { ev: 0.5 }, tone: { contrast: 12 } });
    expect(p.store.get("/exposure/ev")).toBe(0.5);
    await waitFor(() => expect(view.container.querySelectorAll("[data-modified]")).toHaveLength(2));
  });

  it("TC-UNIT-DEVUI-017 Ctrl+U runs the same path", async () => {
    await autoTone(setup().committer, "s1");
    expect(sent("dev_set_params")).toHaveLength(1);
  });

  it("TC-UNIT-DEVUI-017 WB shows the as-shot values; a preset or an edit switches to custom", async () => {
    const view = render(BasicPanel, setup());
    const temp = () => view.getByRole("slider", { name: label("edit.basic.temperature") });
    await waitFor(() => expect(temp().getAttribute("aria-valuenow")).toBe("4300"));
    expect(view.container.querySelector("[data-modified]")).toBeNull();

    await fireEvent.keyDown(view.getByRole("slider", { name: label("edit.basic.tint") }), { key: "ArrowRight" });
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(1));
    expect(sent("dev_set_params")[0]!.patch).toEqual({ wb: { mode: "custom", temp_k: 4300, tint: 8 } });

    await fireEvent.click(view.getByRole("button", { name: label("edit.wb.preset_tungsten") }));
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(2));
    expect(sent("dev_set_params")[1]!.patch).toEqual({ wb: { mode: "custom", temp_k: 2850, tint: 0 } });
  });

  it("has help keys for every control and no serious a11y violations", async () => {
    const view = render(BasicPanel, setup());
    expect(helpRegistry.snapshot().interactiveWithoutKey).toEqual([]);
    expect([...helpRegistry.missing("vi"), ...helpRegistry.missing("en")]).toEqual([]);
    const { violations } = await axe.run(view.container, { rules: { region: { enabled: false } } });
    expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
  });
});

describe("ColorPanel", () => {
  it("TC-UNIT-DEVUI-010 vibrance and saturation, reset in one patch", async () => {
    const view = render(ColorPanel, setup());
    expect(view.getAllByRole("slider")).toHaveLength(2);
    await fireEvent.click(view.getByRole("button", { name: label("edit.panel.reset") }));
    await waitFor(() => expect(sent("dev_set_params")).toHaveLength(1));
    expect(sent("dev_set_params")[0]!.patch).toEqual({ vibrance: null, saturation: null });
    expect(helpRegistry.snapshot().interactiveWithoutKey).toEqual([]);
  });
});

it("registers profile, basic and color in manifest order", () => {
  const registry = createPanelRegistry();
  registerDevelopPanels(registry);
  const ids = registry.visible("edit", "advanced", "right").map((p) => p.id);
  expect(ids.slice(0, 3)).toEqual(["edit.profile", "edit.basic", "edit.color"]);
});
