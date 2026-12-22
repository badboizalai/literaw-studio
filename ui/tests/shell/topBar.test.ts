// TC-UNIT-SHELL-013: every shell control has a full help key. TC-PERF-SHELL-001: module switch frame.
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { tick } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import { helpController } from "../../src/lib/help/help.action";
import { locale, setLocale, tTool } from "../../src/lib/i18n";
import type { ToolKey } from "../../src/lib/i18n/keys.gen";
import en from "../../../locales/en.json";
import viLocale from "../../../locales/vi.json";

const MODULES = ["library", "edit", "retouch", "effects", "export"] as const;
const tab = (m: string) => document.getElementById(`tab-${m}`)!;
const panel = (m: string) => document.getElementById(`module-${m}`);
const menuTitle = (name: string) =>
  [...document.querySelectorAll<HTMLElement>('[role="menubar"] > div > [role="menuitem"]')].find(
    (b) => b.textContent?.trim() === name,
  )!;
const items = () => [...document.querySelectorAll<HTMLElement>('[role="menu"] [role="menuitem"]')];
const key = (code: string, mods: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement ?? document.body, { code, ctrlKey: true, altKey: true, ...mods });

afterEach(async () => {
  cleanup();
  await setLocale("vi");
});

describe("TopBar", () => {
  it("TC-UNIT-SHELL-013 every control, menu items included, has a ToolKey with four fields in vi and en", async () => {
    render(AppShell);
    for (const name of ["Tệp", "Sửa", "Xem", "Trợ giúp"]) {
      await fireEvent.click(menuTitle(name));
      const controls = [...document.querySelectorAll<HTMLElement>("button, input, select, textarea")];
      expect(items().length).toBeGreaterThan(0);
      for (const control of controls) {
        const helpKey = control.dataset.helpKey as ToolKey;
        expect(helpKey, control.outerHTML).toBeTruthy();
        for (const locale of ["vi", "en"]) {
          await setLocale(locale);
          for (const field of ["label", "tooltip_short", "tooltip_long", "guide_anchor"] as const)
            expect(tTool(helpKey, field), `${helpKey}.${field}`).not.toContain("⟦");
        }
        await setLocale("vi");
      }
      await fireEvent.click(menuTitle(name));
    }
  });

  it("AC-U01-17 a disabled menu item says why and does nothing", async () => {
    render(AppShell);
    await fireEvent.click(menuTitle("Tệp"));
    const open = items()[0];
    expect(open.getAttribute("aria-disabled")).toBe("true");
    expect(open.title).toBe(viLocale.common.shell.coming_soon);
    await fireEvent.click(open);
    expect(items().length).toBeGreaterThan(0); // menu stays open
  });

  it("REQ-U01-03 mounts modules on first visit, keeps their DOM and marks hidden ones inert", async () => {
    render(AppShell);
    expect(MODULES.map((m) => !!panel(m))).toEqual([true, false, false, false, false]);
    const library = panel("library")!;
    library.scrollTop = 300;
    await fireEvent.click(tab("edit"));
    expect([library.hidden, library.inert]).toEqual([true, true]);
    expect(tab("edit").getAttribute("aria-selected")).toBe("true");
    await key("Digit1");
    expect(panel("library")).toBe(library);
    expect([library.hidden, library.inert, library.scrollTop]).toEqual([false, false, 300]);
    expect(panel("edit")!.hidden).toBe(true);
    expect(panel("export")).toBeNull();
  });

  it("REQ-U01-03 arrow keys move between tabs and select", async () => {
    render(AppShell);
    tab("library").focus();
    await fireEvent.keyDown(tab("library"), { key: "ArrowLeft" });
    expect(document.activeElement).toBe(tab("export"));
    expect(tab("export").getAttribute("aria-selected")).toBe("true");
    expect(MODULES.map((m) => tab(m).tabIndex)).toEqual([-1, -1, -1, -1, 0]);
  });

  it("AC-U01-14 VI|EN and Ctrl+Alt+L switch every top bar string, an open menu included", async () => {
    render(AppShell);
    await fireEvent.click(menuTitle("Tệp"));
    await key("KeyL");
    await tick();
    expect(locale.current).toBe("en");
    expect(items()[0].textContent).toContain(en.common.menu.file.open);
    expect(tab("library").textContent?.trim()).toBe(en.common.nav.library.label);
    const vi_ = [...document.querySelectorAll<HTMLElement>("[data-locale]")].find((b) => b.dataset.locale === "vi")!;
    await fireEvent.click(vi_);
    expect(locale.current).toBe("vi");
    expect(vi_.getAttribute("aria-pressed")).toBe("true");
    expect(tab("library").textContent?.trim()).toBe(viLocale.common.nav.library.label);
  });

  it("menu shows shortcut keys, closes on Escape and outside click, and suppresses tooltips while open", async () => {
    render(AppShell);
    const title = menuTitle("Sửa");
    const suppress = vi.spyOn(helpController, "setMenuOpen");
    await fireEvent.click(title);
    expect(suppress).toHaveBeenLastCalledWith(true);
    expect(items()[0].textContent).toContain("Ctrl+Z");
    await fireEvent.keyDown(title, { key: "ArrowDown" });
    expect(document.activeElement).toBe(items()[0]);
    await fireEvent.keyDown(items()[0], { key: "Escape" });
    expect([items().length, document.activeElement]).toEqual([0, title]);
    expect(suppress).toHaveBeenLastCalledWith(false);
    await fireEvent.click(title);
    await fireEvent.pointerDown(document.body);
    expect(items().length).toBe(0);
    await fireEvent.click(title);
    await fireEvent.focusOut(title, { relatedTarget: tab("library") });
    expect(items().length).toBe(0);
    suppress.mockRestore();
  });

  it("Help button and Help > Guide ask for the guide", async () => {
    render(AppShell);
    const seen: unknown[] = [];
    const listen = (e: Event) => seen.push((e as CustomEvent).detail.anchor);
    window.addEventListener("help:open-guide", listen);
    await fireEvent.click(document.querySelector("[data-guide]")!);
    await fireEvent.click(menuTitle("Trợ giúp"));
    await fireEvent.click(items()[0]);
    window.removeEventListener("help:open-guide", listen);
    expect(seen).toEqual(Array(2).fill(viLocale.common.shell.help.guide_anchor));
  });

  it("TC-UNIT-SHELL-013 axe finds no serious violation with a menu open", async () => {
    render(AppShell);
    await fireEvent.click(menuTitle("Tệp"));
    const { violations } = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id)).toEqual([]);
  });

  // shortcut: jsdom frame only (no layout or paint); the 100 ms budget is measured in a real browser at T-U01-14.
  it("TC-PERF-SHELL-001 switching between visited modules stays within 100 ms p95", async () => {
    render(AppShell);
    await fireEvent.click(tab("edit"));
    const times: number[] = [];
    for (let i = 0; i < 40; i++) {
      const from = performance.now();
      tab(i % 2 ? "edit" : "library").click();
      await tick();
      times.push(performance.now() - from);
    }
    expect(times.sort((a, b) => a - b)[Math.ceil(times.length * 0.95) - 1]).toBeLessThanOrEqual(100);
  });
});
