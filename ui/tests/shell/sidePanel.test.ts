import { cleanup, fireEvent, render, waitFor, within } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import SidePanel from "../../src/lib/shell/SidePanel.svelte";
import { createPanelRegistry } from "../../src/lib/shell/registry/panels";

const region = (id: string) => document.querySelector<HTMLElement>(`[data-region="${id}"]`)!;
const separator = (id: string) => within(region(id)).getByRole("separator");
const width = (id: string) => Number(separator(id).getAttribute("aria-valuenow"));

afterEach(cleanup);

// TC-UNIT-SHELL-005
it("previews a clamped pointer resize and discards the preview on cancellation", async () => {
  const onresize = vi.fn();
  render(SidePanel, { side: "right", label: "Right", collapsed: false, width: 320, ontoggle: vi.fn(), onresize });
  const splitter = separator("right");
  splitter.setPointerCapture = vi.fn();
  await fireEvent.pointerDown(splitter, { button: 0, pointerId: 1, clientX: 300 });
  await fireEvent.pointerMove(splitter, { pointerId: 1, clientX: 100 });
  expect(width("right")).toBe(480);
  await fireEvent.pointerCancel(splitter, { pointerId: 1 });
  expect(width("right")).toBe(320);
  expect(onresize).not.toHaveBeenCalled();
  await fireEvent.pointerDown(splitter, { button: 0, pointerId: 2, clientX: 300 });
  await fireEvent.pointerMove(splitter, { pointerId: 2, clientX: 500 });
  await fireEvent.pointerUp(splitter, { pointerId: 2, clientX: 500 });
  expect(onresize).toHaveBeenCalledExactlyOnceWith(240);
});

it("renders only registry panels visible in the current module, mode and side", async () => {
  const registry = createPanelRegistry();
  const component = vi.fn(() => import("../../src/lib/shell/hosts/ToastHost.svelte"));
  for (const [id, order] of [["second", 2], ["first", 1]] as const) {
    registry.register({ id, order, module: "edit", region: "right", minLevel: "basic", toolKey: "view.panel.left", paramPaths: [], component });
  }
  const hidden = vi.fn(() => component());
  registry.register({ id: "hidden", order: 0, module: "edit", region: "right", minLevel: "advanced", toolKey: "view.panel.left", paramPaths: [], component: hidden });
  render(SidePanel, {
    side: "right", label: "Right", collapsed: false, width: 320, ontoggle: vi.fn(), onresize: vi.fn(),
    registry, module: "edit", level: "basic",
  });
  await waitFor(() => expect(within(region("right")).getAllByRole("status")).toHaveLength(2));
  expect([...region("right").querySelectorAll("[data-panel]")].map((el) => el.getAttribute("data-panel")))
    .toEqual(["first", "second"]);
  expect(hidden).not.toHaveBeenCalled();
});
