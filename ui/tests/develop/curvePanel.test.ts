// TC-UNIT-DEVUI-013: Curve and Grading panels integrate the editors from the catalog (AC-U03-13, AC-U03-15).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, describe, expect, it, vi } from "vitest";
import CurvePanel from "../../src/lib/develop/panels/CurvePanel.svelte";
import GradingPanel from "../../src/lib/develop/panels/GradingPanel.svelte";
import { helpController } from "../../src/lib/help/help.action";
import { helpRegistry } from "../../src/lib/help/registry.svelte";
import { tTool } from "../../src/lib/i18n";
import type { ParamMeta } from "../../src/lib/ipc/bindings";
import rawJson from "../fixtures/param_catalog.raw.json";

const catalog = rawJson as unknown as ParamMeta[];
const defaults = new Map(catalog.map((m) => [m.path, m.default as unknown]));
const name = (key: Parameters<typeof tTool>[0]) => tTool(key, "label");

function props(values: Record<string, unknown> = {}) {
  const committer = { begin: () => "d1", push: vi.fn(), end: vi.fn(async () => {}) };
  const store = { get: (p: string) => (p in values ? values[p] : defaults.get(p)) };
  return { catalog, store, committer };
}

/** No control without a tool key, and every mounted key has its four fields in vi and en. */
function expectHelpKeys() {
  expect(helpRegistry.snapshot().interactiveWithoutKey).toEqual([]);
  expect([...helpRegistry.missing("vi"), ...helpRegistry.missing("en")]).toEqual([]);
}

async function expectAccessible(root: HTMLElement) {
  const { violations } = await axe.run(root, { rules: { region: { enabled: false } } });
  expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
}

afterEach(() => {
  cleanup();
  helpController.close();
});

describe("CurvePanel", () => {
  it("TC-UNIT-DEVUI-013 channel radios switch the editor; reset clears only the selected channel", async () => {
    const p = props({
      "/curve/g": [
        [0, 0],
        [0.25, 0.3],
        [1, 1],
      ],
    });
    const view = render(CurvePanel, p);
    await fireEvent.click(view.getByRole("radio", { name: name("edit.curve.channel_g") }));
    await fireEvent.click(view.getByRole("button", { name: name("edit.curve.reset_channel") }));
    expect(p.committer.push).toHaveBeenLastCalledWith("/curve/g", null, undefined);
    expectHelpKeys();
    await expectAccessible(view.container);
  });
});

describe("GradingPanel", () => {
  it("TC-UNIT-DEVUI-013 four wheels, each with h/s/l sliders, plus blending and balance", async () => {
    const p = props();
    const view = render(GradingPanel, p);
    expect(view.getAllByRole("slider", { name: name("edit.grading.axis_hue") })).toHaveLength(4);
    await fireEvent.keyDown(view.getAllByRole("slider", { name: name("edit.grading.axis_hue") })[0], {
      key: "ArrowRight",
    });
    expect(p.committer.push.mock.calls.at(-1)?.[0]).toBe("/grading/shadows");
    expect(view.getByRole("slider", { name: name("edit.grading.blending") })).toBeDefined();
    expect(view.getByRole("slider", { name: name("edit.grading.balance") })).toBeDefined();
    expectHelpKeys();
    await expectAccessible(view.container);
  });
});
