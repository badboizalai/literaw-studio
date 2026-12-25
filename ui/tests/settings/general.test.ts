import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import en from "../../../locales/en.json";
import viMessages from "../../../locales/vi.json";
import ImageCanvas from "../../src/lib/canvas/ImageCanvas.svelte";
import { helpController } from "../../src/lib/help/help.action";
import { initI18n, ports } from "../../src/lib/i18n";
import type { Settings_Serialize } from "../../src/lib/ipc/bindings";
import SettingsPage from "../../src/lib/settings/SettingsPage.svelte";
import { settings, watchSettings } from "../../src/lib/settings/store.svelte";
import DialogHost from "../../src/lib/shell/hosts/DialogHost.svelte";

const defaults = {
  locale: "vi",
  theme: "dark",
  ui: { font_scale: 1, canvas_bg: "dark", level: "advanced" },
  tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" },
} as const;
type PanelValues = Pick<Settings_Serialize, "locale" | "theme" | "ui" | "tooltip">;
type Patch = Partial<Pick<PanelValues, "locale" | "theme">> & {
  ui?: Partial<PanelValues["ui"]>;
  tooltip?: Partial<PanelValues["tooltip"]>;
};
let saved: PanelValues;
let stop: () => void;
const write = vi.fn<(patch: Patch) => PanelValues>();
const labels = viMessages.common.settings;
const root = document.documentElement;

beforeEach(() => {
  saved = structuredClone(defaults) as PanelValues;
  write.mockReset().mockImplementation((patch) => {
    saved = {
      ...saved,
      ...patch,
      ui: { ...saved.ui, ...patch.ui },
      tooltip: { ...saved.tooltip, ...patch.tooltip },
    };
    return saved;
  });
  mockIPC((command, args) => {
    if (command === "settings_get") return saved;
    if (command === "settings_set") return write((args as { patch: Patch }).patch);
    throw new Error(command);
  }, { shouldMockEvents: true });
});

afterEach(async () => {
  cleanup();
  stop?.();
  await Promise.resolve();
  clearMocks();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  ports.save = async () => {};
  settings.value = null;
  settings.section = null;
  initI18n("vi");
  delete root.dataset.theme;
  root.style.removeProperty("--font-scale");
});

async function open() {
  stop = watchSettings();
  await waitFor(() => expect(settings.value).not.toBeNull());
  return render(SettingsPage, { onclose: () => {} });
}

async function confirmReset() {
  const dialog = await screen.findByRole("alertdialog");
  await fireEvent.click(within(dialog).getByRole("button", { name: labels.reset_section.label }));
}

// TC-UNIT-SET-009: component coverage for REQ-U09-05/08/24 (desktop E2E is T-U09-13).
describe("General and Hints settings", () => {
  it("persists theme, canvas background and locale and applies them without remounting", async () => {
    const page = await open();
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    vi.spyOn(console, "error").mockImplementation(() => {});
    vi.stubGlobal("ResizeObserver", class {
      observe() {}
      disconnect() {}
    });
    const preview = render(ImageCanvas, {
      sessionId: "general-test",
      source: { start: vi.fn().mockResolvedValue(undefined), stop: vi.fn() },
      imageW: 100,
      imageH: 100,
    });
    const viewport = preview.container.querySelector("[data-canvas-bg]");
    expect(viewport?.getAttribute("data-canvas-bg")).toBe("dark");

    const theme = await page.findByRole("combobox", { name: labels.theme.label });
    await fireEvent.change(theme, { target: { value: "light" } });
    expect(write).toHaveBeenLastCalledWith({ theme: "light" });
    await waitFor(() => expect(root.dataset.theme).toBe("light"));

    const canvas = page.getByRole("combobox", { name: labels.canvas_bg.label });
    await fireEvent.change(canvas, { target: { value: "gray18" } });
    expect(write).toHaveBeenLastCalledWith({ ui: { canvas_bg: "gray18" } });
    await waitFor(() => expect(viewport?.getAttribute("data-canvas-bg")).toBe("gray18"));

    const language = page.getByRole("combobox", { name: labels.language_picker.label });
    await fireEvent.change(language, { target: { value: "en" } });
    expect(write).toHaveBeenLastCalledWith({ locale: "en" });
    expect(await page.findByRole("combobox", { name: en.common.settings.language_picker.label })).toBe(language);
    expect(root.lang).toBe("en");
  });

  it("persists and applies font scale and retains it on subsequent changes", async () => {
    const page = await open();
    const font = await page.findByRole("combobox", { name: labels.font_scale.label });
    await fireEvent.change(font, { target: { value: "1.5" } });
    expect(write).toHaveBeenLastCalledWith({ ui: { font_scale: 1.5 } });
    await waitFor(() => expect(root.style.getPropertyValue("--font-scale")).toBe("1.5"));

    const theme = page.getByRole("combobox", { name: labels.theme.label });
    await fireEvent.change(theme, { target: { value: "auto" } });
    await waitFor(() => expect(root.dataset.theme).toBe("auto"));
    expect(root.style.getPropertyValue("--font-scale")).toBe("1.5");
  });

  it("applies the persisted font scale before opening Settings", async () => {
    saved.ui.font_scale = 1.25;
    stop = watchSettings();
    await waitFor(() => expect(root.style.getPropertyValue("--font-scale")).toBe("1.25"));
  });

  it("persists tooltip mode and delay and applies both to the help controller", async () => {
    const setMode = vi.spyOn(helpController, "setMode");
    const setDelay = vi.spyOn(helpController, "setDelay");
    const page = await open();
    await fireEvent.click(page.getByRole("button", { name: labels.section.hints }));
    const mode = await page.findByRole("combobox", { name: labels.tooltip_mode.label });
    await fireEvent.change(mode, { target: { value: "shift" } });
    expect(write).toHaveBeenLastCalledWith({ tooltip: { mode: "shift" } });
    await waitFor(() => expect(setMode).toHaveBeenLastCalledWith("shift"));

    const delay = page.getByRole("spinbutton", { name: labels.tooltip_delay.label });
    await fireEvent.change(delay, { target: { value: "750" } });
    expect(write).toHaveBeenLastCalledWith({ tooltip: { delay_ms: 750 } });
    await waitFor(() => expect(setDelay).toHaveBeenLastCalledWith(750));
    await fireEvent.change(delay, { target: { value: "2001" } });
    expect(write).toHaveBeenCalledTimes(2);
    expect((delay as HTMLInputElement).value).toBe("750");
  });

  it("asks before either reset and only resets fields shown in that section", async () => {
    render(DialogHost);
    saved.theme = "light";
    saved.ui.font_scale = 1.5;
    saved.tooltip.delay_ms = 750;
    const page = await open();
    const reset = await page.findByRole("button", { name: labels.reset_section.label });
    await fireEvent.click(reset);
    const dialog = await screen.findByRole("alertdialog");
    await fireEvent.click(within(dialog).getByRole("button", { name: viMessages.common.button.cancel }));
    expect(write).not.toHaveBeenCalled();

    await fireEvent.click(reset);
    await confirmReset();
    expect(write).toHaveBeenLastCalledWith({ locale: "vi", theme: "dark", ui: { font_scale: 1, canvas_bg: "dark" } });
    expect(saved.ui.level).toBe("advanced");
    expect(saved.tooltip.delay_ms).toBe(750);

    await fireEvent.click(page.getByRole("button", { name: labels.section.hints }));
    await fireEvent.click(await page.findByRole("button", { name: labels.reset_section.label }));
    await confirmReset();
    expect(write).toHaveBeenLastCalledWith({ tooltip: { mode: "on", delay_ms: 400 } });
    expect(saved.tooltip.detail_level).toBe("rich");
  });
});
