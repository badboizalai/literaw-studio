import { cleanup, fireEvent, render, waitFor, within } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import type { Settings_Serialize } from "../../src/lib/ipc/bindings";
import { setSettings, settings } from "../../src/lib/settings/store.svelte";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import SidePanel from "../../src/lib/shell/SidePanel.svelte";
import { createPanelRegistry } from "../../src/lib/shell/registry/panels";

vi.mock("../../src/lib/settings/store.svelte", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../src/lib/settings/store.svelte")>();
  return { ...actual, setSettings: vi.fn(async () => {}) };
});

vi.mock("../../src/lib/shell/openPaths", () => ({ watchOpenPaths: () => () => {} }));

const region = (id: string) => document.querySelector<HTMLElement>(`[data-region="${id}"]`)!;
const toggle = (id: string) => within(region(id)).getByRole("button");
const expanded = (id: string) => toggle(id).getAttribute("aria-expanded");
const separator = (id: string) => within(region(id)).getByRole("separator");
const width = (id: string) => Number(separator(id).getAttribute("aria-valuenow"));

afterEach(() => {
  cleanup();
  settings.value = null;
  vi.useRealTimers();
  vi.resetAllMocks();
});

// TC-UNIT-SHELL-005
it("restores clamped panel settings and saves resized widths and collapse state", async () => {
  vi.useFakeTimers();
  let panels = { left_width: 150, right_width: 600, filmstrip_collapsed: true };
  settings.value = { ui: { panels } } as unknown as Settings_Serialize;
  vi.mocked(setSettings).mockImplementation(async (patch) => {
    panels = { ...panels, ...patch.ui.panels };
    settings.value = { ui: { panels } } as unknown as Settings_Serialize;
  });
  render(AppShell);
  expect([width("left"), width("right"), expanded("filmstrip")]).toEqual([240, 480, "false"]);

  await fireEvent.keyDown(separator("left"), { key: "ArrowLeft" });
  await fireEvent.keyDown(separator("left"), { key: "ArrowRight" });
  await fireEvent.keyDown(separator("right"), { key: "ArrowLeft" });
  await fireEvent.keyDown(separator("right"), { key: "ArrowRight" });
  expect([width("left"), width("right")]).toEqual([256, 464]);
  expect(setSettings).not.toHaveBeenCalled();

  await fireEvent.click(toggle("left"));
  await fireEvent.click(toggle("filmstrip"));
  await vi.advanceTimersByTimeAsync(500);
  expect(setSettings).toHaveBeenCalledExactlyOnceWith({
    ui: { panels: { left_width: 256, right_width: 464, left_collapsed: true, filmstrip_collapsed: false } },
  });
  cleanup();
  render(AppShell);
  expect([expanded("left"), width("right"), expanded("filmstrip")]).toEqual(["false", panels.right_width, "true"]);
  await fireEvent.click(toggle("left"));
  expect(width("left")).toBe(256);
  await vi.advanceTimersByTimeAsync(500);
});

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
  render(AppShell, { panelRegistry: registry });
  expect(region("right").querySelector("[data-panel]")).toBeNull();
  await fireEvent.click(document.getElementById("tab-edit")!);
  await waitFor(() => expect(within(region("right")).getAllByRole("status")).toHaveLength(2));
  expect([...region("right").querySelectorAll("[data-panel]")].map((el) => el.getAttribute("data-panel")))
    .toEqual(["first", "second"]);
  expect(hidden).not.toHaveBeenCalled();
  settings.value = { ui: { level: "advanced" } } as Settings_Serialize;
  await waitFor(() => expect(hidden).toHaveBeenCalledOnce());
});

// TC-UNIT-SHELL-007
it("uses Tab to toggle both side panels but leaves text entry and IME alone", async () => {
  vi.useFakeTimers();
  render(AppShell);
  const pressTab = (target: HTMLElement, init: KeyboardEventInit = {}) =>
    fireEvent.keyDown(target, { key: "Tab", code: "Tab", ...init });
  const sideStates = () => [expanded("left"), expanded("right")];
  for (const type of ["number", "text"]) {
    const input = document.createElement("input");
    input.type = type;
    region("main").append(input);
    input.focus();
    expect(await pressTab(input)).toBe(true);
    expect(sideStates()).toEqual(["true", "true"]);
    input.remove();
  }

  expect(await pressTab(region("main"), { isComposing: true })).toBe(true);
  const viLang = document.querySelector<HTMLElement>('[data-locale="vi"]')!;
  viLang.focus();
  await fireEvent.keyDown(window, { key: "F1", code: "F1" });
  expect(await pressTab(viLang)).toBe(true);
  expect(sideStates()).toEqual(["true", "true"]);
  await fireEvent.keyDown(window, { key: "Escape", code: "Escape" });

  expect(await pressTab(region("main"))).toBe(false);
  expect(sideStates()).toEqual(["false", "false"]);
  expect(expanded("filmstrip")).toBe("true");
  expect(await pressTab(region("main"))).toBe(false);
  expect(sideStates()).toEqual(["true", "true"]);
  await vi.advanceTimersByTimeAsync(500);
});
