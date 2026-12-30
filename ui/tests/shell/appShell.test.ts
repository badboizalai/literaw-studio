// TC-UNIT-SHELL-001: six labelled landmarks, F6 cycling, axe. TC-INT-FND-002: App renders from locale JSON.
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import axe from "axe-core";
import { createRawSnippet, tick } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import App from "../../src/App.svelte";
import GuideDrawerHost from "../../src/lib/guide/GuideDrawerHost.svelte";
import { createPanelRegistry } from "../../src/lib/shell/registry/panels";
import { setLocale } from "../../src/lib/i18n";
import { commands } from "../../src/lib/ipc/bindings";
import en from "../../../locales/en.json";
import viLocale from "../../../locales/vi.json";

const REGIONS = [
  ["top", "HEADER"],
  ["left", "ASIDE"],
  ["main", "MAIN"],
  ["right", "ASIDE"],
  ["filmstrip", "NAV"],
  ["status", "FOOTER"],
] as const;
const regions = () => [...document.querySelectorAll<HTMLElement>("[data-region]")];

afterEach(async () => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  await setLocale("vi");
});

describe("AppShell", () => {
  it("TC-UNIT-SHELL-001 TC-INT-FND-002 has six landmarks labelled from the locale, in reading order", async () => {
    render(App);
    expect(regions().map((r) => [r.dataset.region, r.tagName])).toEqual(REGIONS.map((r) => [...r]));
    for (const [id, locale] of [["vi", viLocale], ["en", en]] as const) {
      await setLocale(id);
      await tick();
      expect(regions().map((r) => r.getAttribute("aria-label"))).toEqual(
        REGIONS.map(([key]) => locale.common.shell.region[key]),
      );
    }
  });

  it("TC-UNIT-SHELL-001 F6 and Shift+F6 cycle the regions and wrap", async () => {
    render(App);
    const [top, left, , , , status] = regions();
    const press = (shiftKey = false) =>
      fireEvent.keyDown(document.activeElement ?? document.body, { key: "F6", shiftKey });
    await press();
    expect(document.activeElement).toBe(top);
    await press();
    expect(document.activeElement).toBe(left);
    await press(true);
    await press(true);
    expect(document.activeElement).toBe(status);
    await press();
    expect(document.activeElement).toBe(top);
  });

  it("TC-UNIT-SHELL-001 axe finds no landmark or serious violation", async () => {
    render(App);
    const { violations } = await axe.run(document.body, {
      rules: { "color-contrast": { enabled: false } }, // jsdom has no layout
    });
    const bad = violations.filter(
      (v) => v.id.startsWith("landmark-") || v.impact === "serious" || v.impact === "critical",
    );
    expect(bad.map((v) => v.id)).toEqual([]);
  });

  // TC-UNIT-SHELL-009: shell registers edit.undo / edit.redo shortcuts and Edit menu items.
  it("TC-UNIT-SHELL-009 wires Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z and Edit menu undo/redo in AppShell", async () => {
    const { getByRole } = render(App);

    for (const init of [
      { code: "KeyZ", ctrlKey: true },
      { code: "KeyY", ctrlKey: true },
      { code: "KeyZ", ctrlKey: true, shiftKey: true },
    ]) {
      const event = new KeyboardEvent("keydown", { cancelable: true, ...init });
      window.dispatchEvent(event);
      expect(event.defaultPrevented).toBe(true);
    }

    const editMenu = document.querySelector<HTMLButtonElement>('button[data-menu="edit"]');
    expect(editMenu).not.toBeNull();
    await fireEvent.click(editMenu!);
    await tick();

    const undoItem = getByRole("menuitem", { name: new RegExp(viLocale.common.menu.edit.undo) });
    const redoItem = getByRole("menuitem", { name: new RegExp(viLocale.common.menu.edit.redo) });
    expect(undoItem.getAttribute("aria-disabled")).toBe("false");
    expect(redoItem.getAttribute("aria-disabled")).toBe("false");
  });

  it("opens ShortcutSheet on Ctrl+/ and loads ExportDialog on Ctrl+E", async () => {
    vi.spyOn(commands, "appGetState").mockResolvedValue({
      status: "ok",
      data: { openSessions: [{ sessionId: "s1", imageId: "img1", paramsVersion: 0 }], runningJobs: [], safeMode: false },
    });
    vi.spyOn(commands, "expPresetList").mockResolvedValue({ status: "ok", data: [] });
    vi.spyOn(commands, "expEstimate").mockResolvedValue({ status: "ok", data: { bytes: null, seconds: null, lowSpace: null } });
    vi.spyOn(commands, "expPreviewName").mockResolvedValue({ status: "ok", data: { name: "img1.jpg" } });

    const { getByRole, queryByRole } = render(App);
    window.dispatchEvent(new KeyboardEvent("keydown", { code: "Slash", ctrlKey: true, cancelable: true }));
    const sheet = await waitFor(() => getByRole("dialog", { name: viLocale.common.shell.shortcuts_sheet.title }));
    await fireEvent.keyDown(sheet, { key: "Escape" });
    await waitFor(() => expect(queryByRole("dialog")).toBeNull());

    window.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyE", ctrlKey: true, cancelable: true }));
    const exp = await waitFor(() => getByRole("dialog", { name: viLocale.common.dialog.export.title }));
    await fireEvent.keyDown(exp, { key: "Escape" });
    await waitFor(() => expect(queryByRole("dialog")).toBeNull());
  });

  it("reports a guide chunk load error and retries on the next open", async () => {
    let attempts = 0;
    const onerror = vi.fn();
    const loadDrawer = vi.fn(async () => {
      attempts++;
      if (attempts === 1) throw new Error("chunk failed");
      return import("../../src/lib/guide/GuideDrawer.svelte");
    });
    vi.stubGlobal("fetch", vi.fn(async (url: string) =>
      url.endsWith("toc.json")
        ? Response.json({ buildHash: "test", pages: [{ file: "00-gioi-thieu", title: "Intro", sections: [] }] })
        : new Response('<h2 id="ve-app">Giới thiệu</h2>'),
    ));
    const empty = createRawSnippet(() => ({ render: () => "<div></div>" }));
    const { getByRole } = render(GuideDrawerHost, {
      props: {
        module: "library",
        space: 1200,
        children: empty,
        registry: createPanelRegistry(),
        level: "basic",
        ontry: () => {},
        onerror,
        loadDrawer,
      },
    });
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor: "00-gioi-thieu#ve-app" } }));
    await waitFor(() => expect(onerror).toHaveBeenCalledTimes(1));
    expect(document.querySelector("[data-guide-drawer]")).toBeNull();

    window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor: "00-gioi-thieu#ve-app" } }));
    await waitFor(() => expect(getByRole("complementary", { name: viLocale.common.guide.title })).toBeTruthy());
    expect(loadDrawer).toHaveBeenCalledTimes(2);
  });
});
