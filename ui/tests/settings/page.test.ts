// REQ-U09-04, -06, -07, AC-U09-03/05: open with Ctrl+, or the gear, Esc returns focus, jump from search.
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, describe, expect, it } from "vitest";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import SettingsPage from "../../src/lib/settings/SettingsPage.svelte";
import { createSettingsRegistry } from "../../src/lib/settings/registry";
import viLocale from "../../../locales/vi.json";

const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]');
// Any mounted component will do as a section body.
const component = () => import("../../src/lib/shell/LangToggle.svelte");

afterEach(cleanup);

describe("SettingsPage", () => {
  it("AC-U09-03 Ctrl+Comma opens, Esc closes and restores focus, no Save button", async () => {
    render(AppShell);
    const opener = document.getElementById("tab-library")!;
    opener.focus();
    await fireEvent.keyDown(opener, { code: "Comma", ctrlKey: true });
    await waitFor(() => expect(dialog()).not.toBeNull());
    expect(document.activeElement).toBe(dialog()!.querySelector("input"));
    expect(dialog()!.textContent).not.toContain(viLocale.common.button.save);
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it("REQ-U09-04 opens from the gear button", async () => {
    render(AppShell);
    await fireEvent.click(document.querySelector("[data-settings]")!);
    await waitFor(() => expect(dialog()).not.toBeNull());
  });

  it("AC-U09-05 REQ-U09-06 shows registered sections only, jumps from a search result, axe clean", async () => {
    const registry = createSettingsRegistry();
    const base = { keywords: [], controls: [], component };
    registry.register({ ...base, id: "general", order: 10, titleKey: "common.settings.section.general" });
    registry.register({ ...base, id: "shortcuts", order: 60, titleKey: "common.settings.section.shortcuts" });
    registry.register({ ...base, id: "updates", order: 90, titleKey: "common.settings.title", component: undefined });
    render(SettingsPage, { registry, onclose: () => {} });
    const nav = () => [...document.querySelectorAll<HTMLElement>("nav button")];
    const heading = () => document.querySelector("h3")!.textContent;
    expect(nav().map((b) => b.textContent)).toEqual(["Chung", "Phím tắt"]);
    expect(heading()).toBe("Chung");

    const input = document.querySelector("input")!;
    await fireEvent.input(input, { target: { value: "phim tat" } });
    expect(nav().map((b) => b.textContent)).toEqual(["Phím tắt"]);
    await fireEvent.click(nav()[0]);
    expect(heading()).toBe("Phím tắt");
    await fireEvent.input(input, { target: { value: "zzzz" } });
    expect(dialog()!.textContent).toContain(viLocale.common.settings.search_empty);

    const { violations } = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id)).toEqual([]);
  });
});
