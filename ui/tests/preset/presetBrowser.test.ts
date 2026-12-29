// TC-E2E-PRESET-001, TC-E2E-PRESET-002 (component half; Playwright half: e2e/preset). SPEC-L01 T-L01-12.
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import axe from "axe-core";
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

import { t, tTool } from "../../src/lib/i18n";
import { mockInvoke } from "../../src/lib/ipc/mock";
import PresetBrowser from "../../src/lib/preset/PresetBrowser.svelte";
import DialogHost from "../../src/lib/shell/hosts/DialogHost.svelte";
import ToastHost, { toasts } from "../../src/lib/shell/hosts/ToastHost.svelte";

type Reply = (a: Record<string, unknown>) => unknown;
type Group = "tone" | "color" | "wb" | "retouch";

const summary = (id: string, extra: object = {}) => ({
  id,
  hash: "0123456789abcdef",
  source: "user",
  nameText: { vi: `Tên ${id}` },
  category: "general",
  tags: [],
  context: [],
  avoidContext: [],
  amountDefault: 80,
  groups: ["tone", "color", "wb", "retouch"],
  experimental: false,
  verified: false,
  readonly: false,
  favorite: false,
  order: 0,
  ...extra,
});
const done = { paramsVersion: 1, report: { skipped: [], clamped: [] } };

let calls: [string, Record<string, unknown>][] = [];
const sent = (cmd: string) => calls.filter(([c]) => c === cmd).map(([, a]) => a);
let session = 0;

async function setup(replies: Record<string, Reply> = {}) {
  calls = [];
  const table: Record<string, Reply> = {
    preset_list: () => [summary("a"), summary("b", { source: "pack", packId: "p1", verified: true })],
    preset_amount_state: () => ({ active: false }),
    preset_apply: () => done,
    preset_set_amount: () => 2,
    preset_preview: () => ({ gen: 1 }),
    preset_preview_end: () => null,
    preset_save: () => ({ presetId: "new" }),
    ...replies,
  };
  mockInvoke(
    Object.fromEntries(Object.entries(table).map(([cmd, run]) => [cmd, (a = {}) => (calls.push([cmd, a]), run(a))])),
  );
  const internals = (window as unknown as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__;
  Object.assign(internals, { convertFileSrc: (p: string) => `literaw://${p}` });
  const view = render(PresetBrowser, { store: { sessionId: `s${++session}` } });
  render(DialogHost);
  render(ToastHost);
  await view.findAllByRole("option");
  return view;
}

type View = Awaited<ReturnType<typeof setup>>;
const box = (view: View, group: Group) =>
  view.getByRole("checkbox", { name: tTool(`preset.group.${group}`, "label") }) as HTMLInputElement;
const amount = (view: View) =>
  view.getByRole("slider", { name: new RegExp(tTool("preset.card.amount", "label")) }) as HTMLInputElement;
const applyButton = (view: View) => view.getByRole("button", { name: tTool("preset.card.apply", "label") });

afterEach(() => {
  cleanup();
  toasts.clear();
});

describe("PresetBrowser", () => {
  it("TC-E2E-PRESET-001 opt-in groups start off and only ticked groups are applied", async () => {
    const view = await setup();
    const groups: Group[] = ["tone", "color", "wb", "retouch"];
    expect(groups.map((g) => box(view, g).checked)).toEqual([true, true, false, false]);
    await fireEvent.click(box(view, "color"));
    await fireEvent.click(applyButton(view));
    await waitFor(() => expect(sent("preset_apply")).toHaveLength(1));
    expect(sent("preset_apply")[0]).toMatchObject({ presetId: "a", amount: 80, groups: ["tone"] });
    await fireEvent.click(box(view, "wb"));
    await fireEvent.click(applyButton(view));
    await waitFor(() => expect(sent("preset_apply")).toHaveLength(2));
    expect(sent("preset_apply")[1].groups).toEqual(["tone", "wb"]);
  });

  it("TC-E2E-PRESET-002 warns above 130 % without blocking, and can be skipped", async () => {
    const view = await setup();
    const warning = t("common.warning.preset_strong");
    await fireEvent.input(amount(view), { target: { value: "130" } });
    expect(view.queryByText(warning)).toBeNull();
    await fireEvent.input(amount(view), { target: { value: "131" } });
    expect(view.getByText(warning)).toBeTruthy();
    await fireEvent.click(applyButton(view));
    await waitFor(() => expect(sent("preset_apply")[0]?.amount).toBe(131));
    await fireEvent.click(view.getByRole("button", { name: t("common.button.skip") }));
    expect(view.queryByText(warning)).toBeNull();
  });

  it("TC-E2E-PRESET-001 keyboard: arrows select, Enter applies, Shift+arrows step Amount by 5", async () => {
    let applied = false;
    const view = await setup({
      preset_amount_state: () =>
        applied ? { active: true, presetId: "b", amount: 85, groups: ["tone"] } : { active: false },
      preset_apply: () => ((applied = true), done),
    });
    const list = view.getByRole("listbox");
    await fireEvent.keyDown(list, { key: "ArrowDown" });
    expect(list.getAttribute("aria-activedescendant")).toBe(view.getAllByRole("option")[1].id);
    await fireEvent.keyDown(list, { key: "ArrowUp", shiftKey: true });
    expect(amount(view).value).toBe("85");
    await fireEvent.keyDown(list, { key: "Enter" });
    await waitFor(() => expect(sent("preset_apply")[0]).toMatchObject({ presetId: "b", amount: 85 }));
    await waitFor(() => expect(sent("preset_amount_state").length).toBeGreaterThan(1));
    await new Promise((resolve) => setTimeout(resolve)); // let that answer land
    await fireEvent.keyDown(amount(view), { key: "ArrowRight", shiftKey: true });
    await waitFor(() => expect(sent("preset_set_amount").at(-1)?.amount).toBe(90));
  });

  it("TC-E2E-PRESET-001 a detached preset says so and disables Amount", async () => {
    const view = await setup({
      preset_amount_state: () => ({ active: false, presetId: "a", detachedReason: "edited" }),
    });
    await waitFor(() => expect(amount(view).disabled).toBe(true));
    expect(view.getByText(tTool("preset.card.detached", "label"))).toBeTruthy();
  });

  it("TC-E2E-PRESET-001 reports skipped parts", async () => {
    const skipped = [{ path: "look.lut_id", reasonKey: "common.preset.report.skipped", value: null }];
    const view = await setup({ preset_apply: () => ({ paramsVersion: 1, report: { skipped, clamped: [] } }) });
    await fireEvent.click(applyButton(view));
    await view.findByText(t("common.preset.report.skipped", { count: 1 }));
  });

  it("TC-E2E-PRESET-001 labels packs in words and asks before installing an unknown one", async () => {
    const view = await setup({
      preset_import_pack: (a) =>
        a.acceptUnverified
          ? { status: "installed", packId: "p2", imported: 1, trust: "unverified" }
          : { status: "needs_confirmation", packId: "p2" },
    });
    await fireEvent.click(view.getAllByRole("option")[1]);
    expect(view.getByText(t("common.preset.pack_verified"))).toBeTruthy();
    const zone = view.container.querySelector('[data-drop="preset"]')!;
    document.elementFromPoint = () => zone;
    await waitFor(() => expect(bus.handlers.get("tauri://drag-drop")?.size).toBeGreaterThan(0));
    for (const h of bus.handlers.get("tauri://drag-drop")!)
      h({ payload: { paths: ["/x/y.literaw-pack"], position: { x: 1, y: 1 } } });
    await view.findByRole("alertdialog");
    expect(sent("preset_import_pack")).toEqual([{ path: "/x/y.literaw-pack", acceptUnverified: false }]);
    await fireEvent.click(view.getByRole("button", { name: t("common.button.ok") }));
    await waitFor(() => expect(sent("preset_import_pack")[1]?.acceptUnverified).toBe(true));
  });

  it("TC-E2E-PRESET-001 saves the ticked groups; opt-in groups start off", async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.open = true;
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.open = false;
    };
    const view = await setup();
    await fireEvent.click(view.getByRole("button", { name: t("common.button.save") }));
    const panel = view.container.querySelector("dialog")!;
    const boxes = [...panel.querySelectorAll<HTMLInputElement>("input[type=checkbox]")];
    const safe = ["tone", "color", "look", "detail", "effects"];
    expect(boxes.filter((b) => b.checked).map((b) => b.value)).toEqual(safe);
    await fireEvent.input(panel.querySelector("input[type=text]")!, { target: { value: " Tone kem " } });
    await fireEvent.submit(panel.querySelector("form")!);
    await waitFor(() => expect(sent("preset_save")).toHaveLength(1));
    expect(sent("preset_save")[0]).toMatchObject({ name: { vi: "Tone kem" }, groups: safe, category: "general", folder: null });
  });

  it("TC-E2E-PRESET-001 axe finds no violation", async () => {
    const view = await setup();
    const rules = { "color-contrast": { enabled: false }, region: { enabled: false } };
    const { violations } = await axe.run(view.container, { rules });
    expect(violations.map((v) => v.id)).toEqual([]);
  });
});
