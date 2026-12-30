import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { initI18n, t, tTool } from "../../src/lib/i18n";
import type { Settings_Serialize } from "../../src/lib/ipc/bindings";
import SettingsPage from "../../src/lib/settings/SettingsPage.svelte";
import { settings } from "../../src/lib/settings/store.svelte";
import DialogHost from "../../src/lib/shell/hosts/DialogHost.svelte";

const cache = { thumbs_max_gb: 2, ai_max_mb: 2048 };
const paths = { cache_dir: "C:\\Cache", logs_dir: "C:\\Logs", models_dir: null, presets_dir: null };
const write = vi.fn();
const clear = vi.fn();
const move = vi.fn();
const cancelJob = vi.fn();
const stats = vi.fn();

beforeEach(() => {
  initI18n("vi");
  settings.section = "storage";
  settings.value = {
    locale: "vi", theme: "dark",
    ui: { font_scale: 1, canvas_bg: "dark", level: "basic" },
    tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" },
    paths, cache, sidecar: { history_persist: 50 },
  } as Settings_Serialize;
  vi.resetAllMocks();
  stats.mockReturnValue([{ kind: "thumbs", usedMb: 600, limitMb: 2048, items: 2, dir: paths.cache_dir }]);
  mockIPC((command, args) => {
    if (command === "app_get_info") return { os: "windows" };
    if (command === "plugin:path|resolve_directory") return "C:\\Users\\test\\AppData";
    if (command === "plugin:path|join") return (args as { paths: string[] }).paths.join("\\");
    if (command === "cache_stats") return stats();
    if (command === "settings_set") {
      write(args);
      return { ...settings.value, sidecar: { history_persist: 0 } };
    }
    if (command === "app_clear_cache") {
      clear(args);
      void emit("job://done", { jobId: "clear", summary: { freedBytes: 1024 } });
      return "clear";
    }
    if (command === "paths_move") {
      move(args);
      return "move";
    }
    if (command === "job_cancel") {
      cancelJob(args);
      return null;
    }
    throw new Error(command);
  }, { shouldMockEvents: true });
});

afterEach(async () => {
  cleanup();
  await Promise.resolve();
  settings.section = null;
  settings.value = null;
  clearMocks();
});

// TC-UNIT-SET-005
it("shows the read-only sidecar format and log path and applies the History limit", async () => {
  render(SettingsPage, { onclose: () => {} });
  expect(await screen.findByText(".literaw.json", {}, { timeout: 5000 })).toBeTruthy();
  expect(screen.getByText(paths.logs_dir)).toBeTruthy();
  expect(screen.getByText(t("common.settings.sidecar.explain"))).toBeTruthy();
  expect(screen.queryAllByRole("checkbox")).toHaveLength(0);
  const history = screen.getByRole("spinbutton", { name: tTool("common.settings.history_persist", "label") });
  await fireEvent.change(history, { target: { value: "0" } });
  expect(write).toHaveBeenCalledWith({ patch: { sidecar: { history_persist: 0 } } });
});

// TC-UNIT-SET-005
it("updates cache stats after a scan and rejects an out-of-range thumbnail limit", async () => {
  render(SettingsPage, { onclose: () => {} });
  await screen.findByText(/600 MB/);
  stats.mockReturnValue([{ kind: "thumbs", usedMb: 300, limitMb: 2048, items: 1, dir: paths.cache_dir }]);
  await emit("job://done", { jobId: "scan", summary: { kind: "cache.scan" } });
  await screen.findByText(/300 MB/);
  const limit = screen.getByRole("spinbutton", { name: tTool("common.settings.cache.thumbs_limit", "label") });
  await fireEvent.change(limit, { target: { value: "0.5" } });
  expect((await screen.findByRole("alert")).textContent).toMatch(/1.*50/);
  expect(write).not.toHaveBeenCalled();
});

// TC-UNIT-SET-005
it("confirms a clear, reports freed space, and sends a confirmed Unicode move", async () => {
  render(DialogHost);
  const page = render(SettingsPage, { onclose: () => {} });
  const clearAll = await page.findByRole("button", { name: "Xóa tất cả cache" });
  await fireEvent.click(clearAll);
  await fireEvent.click(screen.getByRole("button", { name: t("common.button.cancel") }));
  expect(clear).not.toHaveBeenCalled();
  await fireEvent.click(clearAll);
  await fireEvent.click(screen.getByRole("alertdialog").querySelector("button")!);
  await screen.findByText(/1 KB/);
  expect(clear).toHaveBeenCalledWith({ kind: "all" });

  const dest = "D:\\Cache Ảnh";
  await fireEvent.input(page.getByRole("textbox", { name: "Thư mục cache" }), { target: { value: dest } });
  await fireEvent.click(page.getByRole("button", { name: "Chuyển Thư mục cache" }));
  await fireEvent.click(screen.getByRole("alertdialog").querySelector("button")!);
  await waitFor(() => expect(move).toHaveBeenCalledWith({ dir: "cache", dest, mode: "move" }));
  const cancel = screen.getByRole("button", { name: "Hủy chuyển" }) as HTMLButtonElement;
  await waitFor(() => expect(cancel.disabled).toBe(false));
  await emit("job://progress", { jobId: "move", kind: "paths.move", done: 2, total: 3 });
  const progress = screen.getByRole("progressbar") as HTMLProgressElement;
  await waitFor(() => expect(progress.value).toBe(2));
  expect(progress.max).toBe(3);
  await fireEvent.click(cancel);
  expect(cancelJob).toHaveBeenCalledWith({ jobId: "move" });
  await emit("job://cancelled", { jobId: "move" });
  await waitFor(() => expect(screen.queryByRole("progressbar")).toBeNull());
  expect(screen.getByText(paths.logs_dir)).toBeTruthy();
});
