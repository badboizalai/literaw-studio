// TC-UNIT-SHELL-001: six labelled landmarks, F6 cycling, axe. TC-INT-FND-002: App renders from locale JSON.
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { tick } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import App from "../../src/App.svelte";
import { setLocale } from "../../src/lib/i18n";
import en from "../../../locales/en.json";
import vi from "../../../locales/vi.json";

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
  await setLocale("vi");
});

describe("AppShell", () => {
  it("TC-UNIT-SHELL-001 TC-INT-FND-002 has six landmarks labelled from the locale, in reading order", async () => {
    render(App);
    expect(regions().map((r) => [r.dataset.region, r.tagName])).toEqual(REGIONS.map((r) => [...r]));
    for (const [id, locale] of [["vi", vi], ["en", en]] as const) {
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

    const undoItem = getByRole("menuitem", { name: new RegExp(vi.common.menu.edit.undo) });
    const redoItem = getByRole("menuitem", { name: new RegExp(vi.common.menu.edit.redo) });
    expect(undoItem.getAttribute("aria-disabled")).toBe("false");
    expect(redoItem.getAttribute("aria-disabled")).toBe("false");
  });
});
