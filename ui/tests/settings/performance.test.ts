import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import viMessages from "../../../locales/vi.json";
import { initI18n } from "../../src/lib/i18n";
import type { AppInfo_Serialize, MemoryStats, Settings_Serialize } from "../../src/lib/ipc/bindings";
import SettingsPage from "../../src/lib/settings/SettingsPage.svelte";
import { settings, watchSettings } from "../../src/lib/settings/store.svelte";
import DialogHost from "../../src/lib/shell/hosts/DialogHost.svelte";

const defaults = {
  locale: "vi",
  theme: "dark",
  ui: { font_scale: 1, canvas_bg: "dark", level: "advanced" },
  tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" },
  performance: { preview_quality: "auto", threads: 0, max_sessions: 3 },
} as const;

type PanelValues = Pick<Settings_Serialize, "locale" | "theme" | "ui" | "tooltip" | "performance">;
type Patch = { performance?: Partial<PanelValues["performance"]> };

let saved: PanelValues;
let appInfo: AppInfo_Serialize;
let memStats: MemoryStats;
let stop: () => void;
const write = vi.fn<(patch: Patch) => PanelValues>();
const labels = viMessages.common.settings;

beforeEach(() => {
  saved = structuredClone(defaults) as PanelValues;
  appInfo = {
    version: "0.1.0",
    apiVersion: "1.0.0",
    build: "dev",
    os: "windows",
    gpu: null,
    aiProviders: ["directml"],
    cpuCores: 8,
    ramMb: 16384,
  };
  memStats = {
    ramUsedMb: 512,
    vramUsedMb: 256,
    byCategory: [],
    degradeStep: 0,
  };
  write.mockReset().mockImplementation((patch) => {
    saved = {
      ...saved,
      performance: { ...saved.performance, ...patch.performance },
    };
    return saved;
  });
  mockIPC((command, args) => {
    if (command === "settings_get") return saved;
    if (command === "settings_set") return write((args as { patch: Patch }).patch);
    if (command === "dev_memory_stats") return memStats;
    if (command === "app_get_info") return appInfo;
    throw new Error(command);
  }, { shouldMockEvents: true });
});

afterEach(async () => {
  cleanup();
  stop?.();
  await Promise.resolve();
  clearMocks();
  vi.restoreAllMocks();
  settings.value = null;
  settings.section = null;
  initI18n("vi");
});

async function openPerformance() {
  stop = watchSettings();
  await waitFor(() => expect(settings.value).not.toBeNull());
  const page = render(SettingsPage, { onclose: () => {} });
  await fireEvent.click(page.getByRole("button", { name: labels.section.performance }));
  return page;
}

// TC-UNIT-SET-010: component coverage for REQ-U09-14 / AC-U09-11 (Performance section).
describe("Performance settings", () => {
  it("persists preview quality changes immediately via settings_set", async () => {
    const page = await openPerformance();
    const quality = await page.findByRole("combobox", { name: labels.performance.preview_quality.label });
    await fireEvent.change(quality, { target: { value: "low" } });
    expect(write).toHaveBeenLastCalledWith({ performance: { preview_quality: "low" } });
    await waitFor(() => expect((quality as HTMLSelectElement).value).toBe("low"));
  });

  it("clamps threads to 0..64 and max_sessions to 1..3 before calling settings_set", async () => {
    const page = await openPerformance();
    const threads = await page.findByRole("spinbutton", { name: labels.performance.threads.label });
    const sessions = page.getByRole("spinbutton", { name: labels.performance.max_sessions.label });

    await fireEvent.change(threads, { target: { value: "4" } });
    expect(write).toHaveBeenLastCalledWith({ performance: { threads: 4 } });

    await fireEvent.change(threads, { target: { value: "128" } });
    expect(write).toHaveBeenLastCalledWith({ performance: { threads: 64 } });
    await waitFor(() => expect((threads as HTMLInputElement).value).toBe("64"));

    await fireEvent.change(threads, { target: { value: "-5" } });
    expect(write).toHaveBeenLastCalledWith({ performance: { threads: 0 } });
    await waitFor(() => expect((threads as HTMLInputElement).value).toBe("0"));

    await fireEvent.change(sessions, { target: { value: "2" } });
    expect(write).toHaveBeenLastCalledWith({ performance: { max_sessions: 2 } });

    await fireEvent.change(sessions, { target: { value: "10" } });
    expect(write).toHaveBeenLastCalledWith({ performance: { max_sessions: 3 } });
    await waitFor(() => expect((sessions as HTMLInputElement).value).toBe("3"));

    await fireEvent.change(sessions, { target: { value: "0" } });
    expect(write).toHaveBeenLastCalledWith({ performance: { max_sessions: 1 } });
    await waitFor(() => expect((sessions as HTMLInputElement).value).toBe("1"));
  });

  it("displays RAM/VRAM usage from dev_memory_stats and app_get_info, and warns when RAM < 12 GB", async () => {
    const page = await openPerformance();
    await waitFor(() => expect(page.getByText(/512 MB RAM, 256 MB VRAM/)).toBeTruthy());
    expect(page.queryByText(labels.performance_hint.low_ram_limit)).toBeNull();

    cleanup();
    stop?.();
    appInfo = { ...appInfo, ramMb: 8192 };
    const lowRamPage = await openPerformance();
    await waitFor(() => expect(lowRamPage.getByText(labels.performance_hint.low_ram_limit)).toBeTruthy());
  });

  it("asks before resetting and restores performance defaults on confirm", async () => {
    render(DialogHost);
    saved.performance = { preview_quality: "high", threads: 8, max_sessions: 1 };
    const page = await openPerformance();
    const reset = await page.findByRole("button", { name: labels.reset_section.label });

    await fireEvent.click(reset);
    const dialog = await screen.findByRole("alertdialog");
    await fireEvent.click(within(dialog).getByRole("button", { name: viMessages.common.button.cancel }));
    expect(write).not.toHaveBeenCalled();

    await fireEvent.click(reset);
    const confirmDialog = await screen.findByRole("alertdialog");
    await fireEvent.click(within(confirmDialog).getByRole("button", { name: labels.reset_section.label }));
    expect(write).toHaveBeenLastCalledWith({
      performance: { preview_quality: "auto", threads: 0, max_sessions: 3 },
    });
  });
});
