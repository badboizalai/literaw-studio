import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import axe from "axe-core";
import type { Component } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import en from "../../../../../../locales/en.json";
import viLocale from "../../../../../../locales/vi.json";
import raw from "../../../../../tests/fixtures/param_catalog.raw.json";
import rgb from "../../../../../tests/fixtures/param_catalog.rgb.json";
import { initI18n, tTool } from "../../../i18n";
import type { ToolKey } from "../../../i18n/keys.gen";
import type { ParamMeta } from "../../../ipc/bindings";
import { mockInvoke } from "../../../ipc/mock";
import { createPanelRegistry } from "../../../shell/registry/panels";
import { checkCoverage } from "../../catalog/coverage";
import manifest from "../../catalog/manifest.develop.json";
import { ParamCommitter } from "../../params/commit";
import { DevelopParamStore } from "../../params/paramStore.svelte";
import { registerDevelopPanels, type DevelopPanelProps } from "../register";

const anchor = "08-hieu-ung-anh-sang-film#hieu-ung";
const catalog = raw as ParamMeta[];
const visible = catalog.filter((m) => m.path.startsWith("/effects/") && m.i18n !== null);
const label = (key: ToolKey) => tTool(key, "label");

async function setup(level: "basic" | "advanced") {
  const registry = createPanelRegistry();
  registerDevelopPanels(registry);
  const entry = registry.visible("edit", level, "right").find((p) => p.id === "edit.effects");
  expect(entry?.paramPaths).toEqual(["/effects"]);
  const { default: Panel } = await entry!.component() as { default: Component<DevelopPanelProps & { level: typeof level }> };
  const store = new DevelopParamStore("s1", catalog);
  const committer = new ParamCommitter(store, queueMicrotask);
  const send = vi.fn(() => 1);
  mockInvoke({ dev_set_params: send });
  return { view: render(Panel, { catalog, store, committer, level }), send };
}

afterEach(() => {
  cleanup();
  initI18n("vi");
});

// TC-UNIT-FX-012
it("covers the four v1 groups and only visible catalog leaves, with bilingual help and accessible names", async () => {
  const panel = manifest.panels.find((p) => p.id === "edit.effects");
  expect(panel?.groups.map((g) => g.id)).toEqual(["grain", "vignette", "glow", "halation"]);
  for (const [source, fixture] of [["raw", raw], ["rgb", rgb]] as const) {
    const report = checkCoverage(manifest, fixture as ParamMeta[], source);
    const unmatched = [...report.missing, ...report.extra, ...report.duplicate];
    expect(unmatched.filter((path) => path.startsWith("/effects/"))).toEqual([]);
  }

  const { view } = await setup("advanced");
  expect(view.getAllByRole("slider")).toHaveLength(13);
  expect(view.getAllByRole("combobox")).toHaveLength(1);
  for (const [locale, messages] of [["vi", viLocale], ["en", en]] as const) {
    initI18n(locale);
    for (const meta of visible) {
      const key = meta.i18n as ToolKey;
      const leaf: Record<string, string> = key.split(".").reduce<unknown>(
        (parent, part) => (parent as Record<string, unknown>)[part], messages,
      ) as Record<string, string>;
      expect(Object.keys(leaf).sort()).toEqual(["guide_anchor", "label", "tooltip_long", "tooltip_short"]);
      expect(leaf.guide_anchor).toBe(anchor);
      expect(leaf.tooltip_short.length).toBeGreaterThan(0);
      expect(leaf.tooltip_short.length).toBeLessThanOrEqual(80);
      const role = meta.path.endsWith("/mode") ? "combobox" : "slider";
      const control = await view.findByRole(role, { name: leaf.label });
      expect(control.getAttribute("data-help-key")).toBe(key);
    }
    const modeNames = messages.common.effects.glow_mode;
    expect(view.getByRole("option", { name: modeNames.bloom })).toBeDefined();
    expect(view.getByRole("option", { name: modeNames.orton })).toBeDefined();
    const { violations } = await axe.run(view.container, { rules: { region: { enabled: false } } });
    expect(violations.filter((rule) => rule.impact === "serious" || rule.impact === "critical")).toEqual([]);
  }
});

// TC-UNIT-FX-012
it("keeps only the catalog's basic leaves in Basic and sends edits and resets through History", async () => {
  const basic = await setup("basic");
  expect(basic.view.getAllByRole("slider")).toHaveLength(visible.filter((m) => m.tier === "basic").length);
  expect(basic.view.queryByRole("combobox")).toBeNull();
  cleanup();

  const { view, send } = await setup("advanced");
  const grain = view.getByRole("slider", { name: label("effects.grain.amount") });
  await fireEvent.keyDown(grain, { key: "ArrowRight" });
  await waitFor(() => expect(send).toHaveBeenCalledWith(expect.objectContaining({
    patch: { effects: { grain: { amount: 1 } } }, coalesceKey: expect.any(String),
  })));
  await fireEvent.dblClick(grain);
  await waitFor(() => expect(grain.getAttribute("aria-valuenow")).toBe("0"));

  const mode = view.getByRole("combobox", { name: label("effects.glow.mode") }) as HTMLSelectElement;
  expect(mode.value).toBe("bloom");
  await fireEvent.change(mode, { target: { value: "orton" } });
  await waitFor(() => expect(send).toHaveBeenLastCalledWith(expect.objectContaining({
    patch: { effects: { glow: { mode: "orton" } } },
  })));
  await fireEvent.keyDown(mode, { key: "Delete" });
  await waitFor(() => expect(mode.value).toBe("bloom"));

  await fireEvent.keyDown(grain, { key: "End" });
  await waitFor(() => expect(grain.getAttribute("aria-valuenow")).toBe("100"));
  await fireEvent.click(view.getByRole("button", { name: label("edit.panel.reset") }));
  await waitFor(() => expect(send).toHaveBeenLastCalledWith(expect.objectContaining({
    patch: { effects: null }, label: "reset",
  })));
  expect(grain.getAttribute("aria-valuenow")).toBe("0");
});
