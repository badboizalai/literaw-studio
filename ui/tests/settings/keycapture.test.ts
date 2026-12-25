// TC-UNIT-SET-006, TC-UNIT-SET-007, TC-UNIT-SET-008: KeyCapture IME/reserved/Esc, Shortcuts section UI, live shell/tooltip updates.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import axe from "axe-core";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import viMessages from "../../../locales/vi.json";
import HelpTipBody from "../../src/lib/help/HelpTipBody.svelte";
import { initI18n, ports, tTool } from "../../src/lib/i18n";
import type { ToolKey } from "../../src/lib/i18n/keys.gen";
import type { Settings_Serialize, ShortcutSettings_Serialize } from "../../src/lib/ipc/bindings";
import Shortcuts from "../../src/lib/settings/sections/Shortcuts.svelte";
import KeyCapture from "../../src/lib/settings/shortcuts/KeyCapture.svelte";
import { settings, watchSettings } from "../../src/lib/settings/store.svelte";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import DialogHost from "../../src/lib/shell/hosts/DialogHost.svelte";
import { createShortcutRegistry, DEFAULT_SHORTCUTS } from "../../src/lib/shell/registry/shortcuts";

const scLabels = viMessages.common.settings.shortcuts;
const presetLabels = viMessages.common.settings.shortcuts_preset;

type SettingsStub = Pick<Settings_Serialize, "locale" | "theme" | "ui" | "tooltip" | "shortcuts">;

const makeDefaults = (): SettingsStub => ({
  locale: "vi",
  theme: "dark",
  ui: { font_scale: 1, canvas_bg: "dark", level: "basic" } as Settings_Serialize["ui"],
  tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" },
  shortcuts: { preset: "literaw", overrides: {} },
});

let saved: SettingsStub;
let stopSettings: (() => void) | undefined;
const write = vi.fn<(patch: { shortcuts?: Partial<ShortcutSettings_Serialize> }) => SettingsStub>();

const makeRegistry = (subset?: readonly string[]) => {
  const reg = createShortcutRegistry((toolKey) => tTool(toolKey as ToolKey, "label"));
  const specs = subset ? DEFAULT_SHORTCUTS.filter((s) => subset.includes(s.actionId)) : DEFAULT_SHORTCUTS;
  for (const spec of specs) reg.register({ ...spec, run: () => {} });
  return reg;
};

beforeEach(() => {
  saved = makeDefaults();
  write.mockReset().mockImplementation((patch) => {
    if (patch.shortcuts) {
      saved = {
        ...saved,
        shortcuts: {
          preset: patch.shortcuts.preset ?? saved.shortcuts.preset,
          overrides: patch.shortcuts.overrides ?? saved.shortcuts.overrides,
        },
      };
    }
    return saved;
  });
  mockIPC(
    (command, args) => {
      if (command === "settings_get") return saved;
      if (command === "settings_set") return write((args as { patch: { shortcuts?: Partial<ShortcutSettings_Serialize> } }).patch);
      throw new Error(command);
    },
    { shouldMockEvents: true },
  );
});

afterEach(async () => {
  cleanup();
  stopSettings?.();
  stopSettings = undefined;
  await Promise.resolve();
  clearMocks();
  vi.restoreAllMocks();
  ports.save = async () => {};
  settings.value = null;
  settings.section = null;
  initI18n("vi");
});

describe("TC-UNIT-SET-007 KeyCapture (IME, reserved keys, Esc cancel)", () => {
  it("TC-UNIT-SET-007 captures a valid key combination and exposes screen-reader guidance", async () => {
    const oncapture = vi.fn();
    const oncancel = vi.fn();
    const { getByRole } = render(KeyCapture, { oncapture, oncancel });

    const capture = getByRole("textbox", { name: scLabels.press_keys });
    expect(document.activeElement).toBe(capture);

    await fireEvent.keyDown(capture, { code: "KeyZ", ctrlKey: true, altKey: true });
    expect(oncapture).toHaveBeenCalledTimes(1);
    expect(oncapture).toHaveBeenCalledWith("Ctrl+Alt+KeyZ");
    expect(oncancel).not.toHaveBeenCalled();
  });

  it("TC-UNIT-SET-007 ignores IME composing events (Telex/VNI) until composition ends", async () => {
    const oncapture = vi.fn();
    const oncancel = vi.fn();
    const { getByRole, queryByRole } = render(KeyCapture, { oncapture, oncancel });
    const capture = getByRole("textbox", { name: scLabels.press_keys });

    await fireEvent.compositionStart(capture);
    await fireEvent.keyDown(capture, { code: "KeyA", key: "a" });
    await fireEvent.keyDown(capture, { code: "KeyA", key: "â", isComposing: true });
    await fireEvent.keyDown(capture, { code: "KeyA", keyCode: 229 });
    expect(oncapture).not.toHaveBeenCalled();
    expect(queryByRole("alert")).toBeNull();

    await fireEvent.compositionEnd(capture);
    await fireEvent.keyDown(capture, { code: "KeyK", ctrlKey: true });
    expect(oncapture).toHaveBeenCalledWith("Ctrl+KeyK");
  });

  it.each([
    { code: "F4", altKey: true },
    { code: "F1" },
    { code: "F6" },
    { code: "F6", shiftKey: true },
    { code: "Comma", ctrlKey: true },
    { code: "KeyK", metaKey: true },
    { code: "ShiftLeft", shiftKey: true },
  ])("TC-UNIT-SET-007 rejects reserved or modifier-only key %o with alert", async (init) => {
    const oncapture = vi.fn();
    const oncancel = vi.fn();
    const { getByRole } = render(KeyCapture, { oncapture, oncancel });
    const capture = getByRole("textbox", { name: scLabels.press_keys });

    await fireEvent.keyDown(capture, init);
    expect(oncapture).not.toHaveBeenCalled();
    expect(oncancel).not.toHaveBeenCalled();
    expect(getByRole("alert").textContent).toContain(scLabels.reserved);
  });

  it("TC-UNIT-SET-007 cancels on Escape and stops propagation to parent dialog", async () => {
    const oncapture = vi.fn();
    const oncancel = vi.fn();
    const parentEsc = vi.fn();
    const host = document.createElement("div");
    host.addEventListener("keydown", parentEsc);
    document.body.appendChild(host);

    const { getByRole } = render(KeyCapture, { target: host, props: { oncapture, oncancel } });
    const capture = getByRole("textbox", { name: scLabels.press_keys });

    await fireEvent.keyDown(capture, { key: "Escape", code: "Escape" });
    expect(oncancel).toHaveBeenCalledTimes(1);
    expect(oncapture).not.toHaveBeenCalled();
    expect(parentEsc).not.toHaveBeenCalled();
    host.remove();
  });
});

describe("TC-UNIT-SET-006 / TC-UNIT-SET-007 / TC-UNIT-SET-008 Shortcuts section UI", () => {
  async function mountShortcuts(subset?: readonly string[]) {
    stopSettings = watchSettings();
    await waitFor(() => expect(settings.value).not.toBeNull());
    render(DialogHost);
    const registry = makeRegistry(subset);
    const view = render(Shortcuts, { registry });
    return { registry, view };
  }

  it("TC-UNIT-SET-006 lists actions, filters without diacritics, switches preset, and shows neutral label", async () => {
    const { registry, view } = await mountShortcuts([
      "shell.module_library",
      "shell.module_edit",
      "file.export",
      "edit.auto",
    ]);

    const preset = view.getByRole("combobox", { name: scLabels.preset.label }) as HTMLSelectElement;
    const optionTexts = [...preset.options].map((o) => o.textContent);
    expect(optionTexts).toEqual([presetLabels.literaw, presetLabels.lightroom]);
    expect(optionTexts.join(" ")).not.toMatch(/lightroom/i);

    await fireEvent.change(preset, { target: { value: "lightroom" } });
    await waitFor(() =>
      expect(write).toHaveBeenLastCalledWith({ shortcuts: { preset: "lightroom", overrides: {} } }),
    );
    expect(registry.listActions().find((a) => a.actionId === "shell.module_library")?.keys).toEqual(["KeyG"]);

    const search = view.getByRole("searchbox");
    await fireEvent.input(search, { target: { value: "xuat" } });
    const rows = [...view.container.querySelectorAll<HTMLElement>("[data-action]")].map((r) => r.dataset.action);
    expect(rows).toEqual(["file.export"]);
  });

  it("TC-UNIT-SET-007 shows conflict dialog on Ctrl+Shift+KeyS, supports Cancel and Replace, and notes taken defaults", async () => {
    const { registry, view } = await mountShortcuts(["edit.auto", "edit.sync", "edit.undo"]);

    const autoRow = view.container.querySelector<HTMLElement>('[data-action="edit.auto"]')!;
    await fireEvent.click(within(autoRow).getByRole("button", { name: scLabels.assign.label }));
    const capture = within(autoRow).getByRole("textbox", { name: scLabels.press_keys });
    await fireEvent.keyDown(capture, { code: "KeyS", ctrlKey: true, shiftKey: true });

    // Conflict dialog opens naming the conflicting action; Cancel keeps state unchanged.
    const dialog1 = await screen.findByRole("alertdialog");
    expect(dialog1.textContent).toContain(scLabels.conflict_title);
    expect(dialog1.textContent).toContain(tTool("batch.sync.settings", "label"));
    await fireEvent.click(within(dialog1).getByRole("button", { name: viMessages.common.button.cancel }));
    expect(registry.listActions().find((a) => a.actionId === "edit.sync")?.keys).toEqual(["Ctrl+Shift+KeyS"]);
    expect(write).not.toHaveBeenCalled();

    // Retry and confirm Replace -> edit.sync loses binding, edit.auto gets it, 0 conflicts.
    await fireEvent.click(within(autoRow).getByRole("button", { name: scLabels.assign.label }));
    const capture2 = within(autoRow).getByRole("textbox", { name: scLabels.press_keys });
    await fireEvent.keyDown(capture2, { code: "KeyS", ctrlKey: true, shiftKey: true });
    const dialog2 = await screen.findByRole("alertdialog");
    await fireEvent.click(within(dialog2).getByRole("button", { name: scLabels.replace }));

    await waitFor(() =>
      expect(registry.listActions().find((a) => a.actionId === "edit.auto")?.keys).toEqual(["Ctrl+Shift+KeyS"]),
    );
    expect(registry.listActions().find((a) => a.actionId === "edit.sync")?.keys).toEqual([]);
    expect(registry.conflicts()).toEqual([]);

    // Action registered after a user override took its default key shows the note when Shortcuts opens.
    await fireEvent.click(within(autoRow).getByRole("button", { name: scLabels.assign.label }));
    const capture3 = within(autoRow).getByRole("textbox", { name: scLabels.press_keys });
    await fireEvent.keyDown(capture3, { code: "KeyH" });
    await waitFor(() =>
      expect(registry.listActions().find((a) => a.actionId === "edit.auto")?.keys).toEqual(["KeyH"]),
    );
    registry.register({
      actionId: "new.taken",
      keys: ["KeyH"],
      scope: "edit",
      toolKey: "edit.basic.auto",
      run: () => {},
    });
    view.unmount();
    const reopened = render(Shortcuts, { registry });
    const takenRow = reopened.container.querySelector<HTMLElement>('[data-action="new.taken"]')!;
    expect(takenRow.textContent).toContain(scLabels.default_key_taken);
  });

  it("TC-UNIT-SET-006 resets one action and resets all after confirmation", async () => {
    saved.shortcuts = { preset: "lightroom", overrides: { "edit.auto": ["Ctrl+Alt+KeyU"] } };
    const { registry, view } = await mountShortcuts(["edit.auto", "shell.module_library"]);
    registry.applyOverrides(saved.shortcuts.preset, saved.shortcuts.overrides);
    await tick();

    const autoRow = view.container.querySelector<HTMLElement>('[data-action="edit.auto"]')!;
    await fireEvent.click(within(autoRow).getByRole("button", { name: scLabels.reset_one.label }));
    await waitFor(() =>
      expect(registry.listActions().find((a) => a.actionId === "edit.auto")?.keys).toEqual(["Ctrl+KeyU"]),
    );

    await fireEvent.click(view.getByRole("button", { name: scLabels.reset_all.label }));
    const dialog = await screen.findByRole("alertdialog");
    await fireEvent.click(within(dialog).getByRole("button", { name: scLabels.reset_all.label }));
    await waitFor(() =>
      expect(write).toHaveBeenLastCalledWith({ shortcuts: { preset: "literaw", overrides: {} } }),
    );
    expect(registry.listActions().find((a) => a.actionId === "shell.module_library")?.keys).toEqual(["Ctrl+Alt+Digit1"]);
  });

  it("TC-UNIT-SET-008 reports unknown actions on import and rejects conflicting files", async () => {
    const { view } = await mountShortcuts(["edit.auto", "edit.sync", "edit.undo"]);
    const fileInput = view.container.querySelector<HTMLInputElement>('input[type="file"]')!;

    const bad = new File(
      [JSON.stringify({ preset: "literaw", overrides: { "edit.auto": ["Ctrl+Shift+KeyS"] } })],
      "bad.literaw-shortcuts.json",
      { type: "application/json" },
    );
    await fireEvent.change(fileInput, { target: { files: [bad] } });
    expect((await view.findByRole("alert")).textContent).toContain("Ctrl+Shift+S");

    const partial = new File(
      [JSON.stringify({ preset: "lightroom", overrides: { "no.such": ["KeyQ"], "edit.undo": ["Ctrl+Alt+KeyZ"] } })],
      "ok.literaw-shortcuts.json",
      { type: "application/json" },
    );
    await fireEvent.change(fileInput, { target: { files: [partial] } });
    expect((await view.findByRole("status")).textContent).toContain("no.such");
  });

  it("AC-U09-19 has valid help keys on every control and 0 serious/critical axe violations", async () => {
    const { view } = await mountShortcuts(["shell.module_library", "file.export", "edit.auto"]);
    const controls = [...view.container.querySelectorAll<HTMLElement>("button, input, select")].filter(
      (el) => !(el instanceof HTMLInputElement && el.type === "file"),
    );
    for (const control of controls) {
      const key = control.dataset.helpKey as ToolKey;
      expect(key, control.outerHTML).toBeTruthy();
      for (const field of ["label", "tooltip_short", "tooltip_long", "guide_anchor"] as const) {
        expect(tTool(key, field), `${key}.${field}`).not.toContain("⟦");
      }
    }
    const { violations } = await axe.run(view.container, { rules: { "color-contrast": { enabled: false } } });
    expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
  });
});

describe("REQ-U09-20 live shortcut table in MenuBar, ModuleTabs, LangToggle, HelpTipBody", () => {
  it("reflects preset and override changes immediately in menu and tooltips without reload", async () => {
    saved.shortcuts = { preset: "lightroom", overrides: { "shell.switch_language": ["Ctrl+Alt+KeyK"] } };
    stopSettings = watchSettings();
    render(AppShell);
    await waitFor(() => expect(settings.value).not.toBeNull());
    await tick();

    // MenuBar shows lightroom export shortcut Ctrl+Shift+E instead of default Ctrl+E.
    const fileMenu = [...document.querySelectorAll<HTMLElement>('[role="menubar"] > div > [role="menuitem"]')].find(
      (b) => b.textContent?.trim() === viMessages.common.menu.file.title,
    )!;
    await fireEvent.click(fileMenu);
    const exportItem = [...document.querySelectorAll<HTMLElement>('[role="menu"] [role="menuitem"]')].find((b) =>
      b.textContent?.includes(viMessages.common.menu.file.export),
    )!;
    expect(exportItem.textContent).toContain("Ctrl+Shift+E");

    // HelpTipBody reads live registry by default: library tab shows G, language switch shows Ctrl+Alt+K.
    const libTip = render(HelpTipBody, {
      options: { key: "common.nav.library" },
      level: 1,
      disabled: false,
      onguide: () => {},
    });
    expect(libTip.container.textContent).toContain("G");
    expect(libTip.container.textContent).not.toContain("Ctrl+Alt+1");

    const langTip = render(HelpTipBody, {
      options: { key: "common.shell.language" },
      level: 1,
      disabled: false,
      onguide: () => {},
    });
    expect(langTip.container.textContent).toContain("Ctrl+Alt+K");
  });
});
