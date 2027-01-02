// TC-UNIT-DEVUI-019: HSL, Detail and Optics panels: help keys and disabled reasons (REQ-U03-28).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, describe, expect, it, vi } from "vitest";
import DetailPanel from "../../src/lib/develop/panels/DetailPanel.svelte";
import HslPanel from "../../src/lib/develop/panels/HslPanel.svelte";
import OpticsPanel from "../../src/lib/develop/panels/OpticsPanel.svelte";
import { registerDevelopPanels } from "../../src/lib/develop/panels/register";
import { helpController } from "../../src/lib/help/help.action";
import { helpRegistry } from "../../src/lib/help/registry.svelte";
import { t, tTool } from "../../src/lib/i18n";
import type { ParamMeta } from "../../src/lib/ipc/bindings";
import { createPanelRegistry } from "../../src/lib/shell/registry/panels";
import rawJson from "../fixtures/param_catalog.raw.json";

const catalog = rawJson as unknown as ParamMeta[];
const defaults = new Map(catalog.map((m) => [m.path, m.default as unknown]));

function props(values: Record<string, unknown> = {}) {
  const committer = { begin: () => "d1", push: vi.fn(), end: async () => {} };
  const store = { get: (p: string) => (p in values ? values[p] : defaults.get(p)) };
  return { catalog, store, committer };
}

/** No control without a tool key, and every mounted key has its four fields in vi and en. */
function expectHelpKeys() {
  expect(helpRegistry.snapshot().interactiveWithoutKey).toEqual([]);
  expect(helpRegistry.snapshot().keys.length).toBeGreaterThan(0);
  expect([...helpRegistry.missing("vi"), ...helpRegistry.missing("en")]).toEqual([]);
}

async function expectAccessible(root: HTMLElement) {
  const { violations } = await axe.run(root, { rules: { region: { enabled: false } } });
  expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
}

/** Text of the tooltip that opens when `el` is hovered. */
async function tooltipOf(el: Element) {
  vi.useFakeTimers();
  await fireEvent.pointerEnter(el);
  await vi.advanceTimersByTimeAsync(1000);
  return document.body.textContent!;
}

afterEach(() => {
  cleanup();
  helpController.close();
  vi.useRealTimers();
});

describe("HslPanel", () => {
  it("TC-UNIT-DEVUI-019 one tab per H/S/L with the 8 bands, hue first", async () => {
    const p = props();
    const view = render(HslPanel, p);
    const selected = () => view.getAllByRole("tab").map((tab) => tab.getAttribute("aria-selected"));
    const red = () => view.getByRole("slider", { name: tTool("edit.hsl.red", "label") });
    expect(selected()).toEqual(["true", "false", "false"]);
    expect(view.getAllByRole("slider")).toHaveLength(8);
    await fireEvent.keyDown(red(), { key: "End" });
    expect(p.committer.push).toHaveBeenLastCalledWith("/hsl/red/h", 100, undefined);

    await fireEvent.keyDown(view.getAllByRole("tab")[0], { key: "ArrowRight" });
    expect(selected()).toEqual(["false", "true", "false"]);
    await fireEvent.keyDown(red(), { key: "End" });
    expect(p.committer.push).toHaveBeenLastCalledWith("/hsl/red/s", 100, undefined);
    expectHelpKeys();
    await expectAccessible(view.container);
  });
});

describe("DetailPanel", () => {
  const view100 = { zoomTo: vi.fn() };

  it("TC-UNIT-DEVUI-019 help keys, 100 % button and demosaic select", async () => {
    const p = props();
    const view = render(DetailPanel, { ...p, view: view100, aiModelReady: true });
    await fireEvent.click(view.getByRole("button", { name: tTool("edit.detail.view_100", "label") }));
    expect(view100.zoomTo).toHaveBeenCalledWith("actual");
    const select = view.getByRole("combobox") as HTMLSelectElement;
    expect(select.selectedOptions[0].textContent).toBe(tTool("edit.detail.demosaic_method_auto", "label"));
    await fireEvent.change(select, { target: { selectedIndex: 2 } });
    expect(p.committer.push).toHaveBeenLastCalledWith("/demosaic/method", "hq");
    expectHelpKeys();
    await expectAccessible(view.container);
  });

  it("TC-UNIT-DEVUI-019 AI denoise without its model is locked and says why", async () => {
    const p = props();
    const view = render(DetailPanel, { ...p, view: view100, aiModelReady: false });
    const toggle = view.getByRole("switch");
    expect(toggle.getAttribute("aria-disabled")).toBe("true");
    await fireEvent.click(toggle);
    expect(p.committer.push).not.toHaveBeenCalled();
    expect(await tooltipOf(toggle)).toContain(t("common.error.model_required"));
  });

  it("TC-UNIT-DEVUI-019 the AI strength slider shows only while AI is on, which can always be turned off", async () => {
    const strength = { name: tTool("edit.detail.ai_denoise_strength", "label") };
    const off = render(DetailPanel, { ...props(), view: view100, aiModelReady: true });
    expect(off.queryByRole("slider", strength)).toBeNull();
    cleanup();
    const p = props({ "/denoise/mode": "ai" });
    const on = render(DetailPanel, { ...p, view: view100, aiModelReady: false });
    expect(on.getByRole("slider", strength)).toBeDefined();
    await fireEvent.click(on.getByRole("switch"));
    expect(p.committer.push).toHaveBeenLastCalledWith("/denoise/mode", "classic");
    expectHelpKeys();
  });
});

describe("OpticsPanel", () => {
  it("TC-UNIT-DEVUI-019 shows the matched lens with every control enabled", async () => {
    const view = render(OpticsPanel, { ...props(), lensName: "RF 35mm F1.8" });
    expect(view.container.textContent).toContain("RF 35mm F1.8");
    for (const el of view.container.querySelectorAll("[role=switch], [role=slider]")) {
      expect(el.getAttribute("aria-disabled")).toBe("false");
    }
    expectHelpKeys();
    await expectAccessible(view.container);
  });

  it("TC-UNIT-DEVUI-019 without a profile the profile controls are locked with a reason; CA stays", async () => {
    const view = render(OpticsPanel, { ...props(), lensName: null });
    const reason = t("common.empty.no_lens_profile");
    expect(view.container.textContent).toContain(reason);
    const by = (role: string, key: "lens_profile" | "distortion" | "vignette_fix" | "chromatic") =>
      view.getByRole(role, { name: tTool(`edit.optics.${key}`, "label") });
    for (const el of [by("switch", "lens_profile"), by("slider", "distortion"), by("slider", "vignette_fix")]) {
      expect(el.getAttribute("aria-disabled")).toBe("true");
    }
    expect(by("switch", "chromatic").getAttribute("aria-disabled")).toBe("false");
    expect(await tooltipOf(by("slider", "distortion"))).toContain(t("common.tooltip.disabled_reason", { reason }));
  });
});

describe("registerDevelopPanels", () => {
  it("registers the panels at their levels with their manifest sections", () => {
    const registry = createPanelRegistry();
    registerDevelopPanels(registry);
    expect(registry.visible("edit", "basic", "right").map((d) => d.id)).toEqual([
      "edit.profile",
      "edit.basic",
      "edit.color",
      "edit.effects",
      "edit.crop",
    ]);
    expect(registry.visible("edit", "advanced", "right").map((d) => [d.id, d.paramPaths])).toEqual([
      ["edit.profile", ["/profile", "/look"]],
      ["edit.basic", ["/wb", "/exposure", "/tone", "/presence"]],
      ["edit.color", ["/vibrance", "/saturation"]],
      ["edit.curve", ["/curve"]],
      ["edit.hsl", ["/hsl"]],
      ["edit.grading", ["/grading"]],
      ["edit.detail", ["/sharpen", "/denoise", "/demosaic"]],
      ["edit.optics", ["/lens"]],
      ["edit.effects", ["/effects"]],
      ["edit.crop", ["/geometry"]],
    ]);
  });
});
