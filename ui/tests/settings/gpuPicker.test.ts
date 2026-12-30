import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { initI18n, t } from "../../src/lib/i18n";
import type { GpuAdapter_Serialize, Settings_Serialize } from "../../src/lib/ipc/bindings";
import SettingsPage from "../../src/lib/settings/SettingsPage.svelte";
import { settings } from "../../src/lib/settings/store.svelte";
import DialogHost from "../../src/lib/shell/hosts/DialogHost.svelte";
import { toasts } from "../../src/lib/shell/hosts/ToastHost.svelte";

const rows: GpuAdapter_Serialize[] = [
  { id: "intel", name: "Intel Xe", vendor: "Intel", vramMb: 1024, integrated: true,
    tier: "C", driverVersion: "31.0", inUse: true, blockedReason: null, backends: ["dx12", "vulkan"] },
  { id: "nvidia", name: "RTX 4060", vendor: "NVIDIA", vramMb: 8192, integrated: false,
    tier: "B", driverVersion: "551.0", inUse: false, blockedReason: "Driver 551.0", backends: ["dx12", "vulkan"] },
  { id: "warp", name: "WARP", vendor: "Microsoft", vramMb: 0, integrated: false,
    tier: "C", driverVersion: null, inUse: false, blockedReason: null, backends: ["warp"] },
];
const select = vi.fn();
const selftest = vi.fn();
const save = vi.fn();
const key = (suffix: string) => t(`common.settings.gpu.${suffix}`);

beforeEach(() => {
  initI18n("vi");
  settings.section = "performance";
  settings.value = {
    ui: { level: "basic" },
    performance: { preview_quality: "auto", threads: 0, max_sessions: 3 },
    gpu: { adapter: "intel", backend: "dx12", pending_switch: null },
  } as Settings_Serialize;
  select.mockReset().mockReturnValue("gpu-job");
  selftest.mockReset().mockReturnValue({ tier: "C", warp: false, backend: "dx12", adapterName: "Intel Xe", ms: 240 });
  save.mockReset().mockImplementation(() => settings.value);
  mockIPC((command, args) => {
    if (command === "gpu_list_adapters") return rows;
    if (command === "gpu_select") return select(args);
    if (command === "app_gpu_selftest") return selftest(args);
    if (command === "onboarding_get_state") return { gpu: { verdict: "slow", adapterName: "Intel Xe", selftestMs: 300 } };
    if (command === "settings_set") return save(args);
    if (command === "dev_memory_stats" || command === "app_get_info") throw new Error(command);
    throw new Error(command);
  }, { shouldMockEvents: true });
});

afterEach(async () => {
  cleanup();
  toasts.clear();
  await Promise.resolve();
  clearMocks();
  settings.value = null;
  settings.section = null;
});

const mount = () => render(SettingsPage, { onclose: () => {} });
const adapter = () => screen.findByRole<HTMLSelectElement>("combobox", { name: key("adapter.label") });

// TC-E2E-SET-003: UI coverage with mock IPC. Desktop E2E belongs to T-U09-13.
it("lists the active and blocked adapters with their hardware details", async () => {
  mount();
  const picker = await adapter();
  expect(picker.value).toBe("intel");
  expect(within(picker).getByRole<HTMLOptionElement>("option", { name: "RTX 4060" }).disabled).toBe(true);
  expect(screen.getByText("Driver 551.0")).toBeTruthy();
  expect(screen.getByText(/NVIDIA.*8.*B.*551\.0/)).toBeTruthy();
  expect(screen.getByText(key("in_use"))).toBeTruthy();
  expect(await screen.findByText(/300/)).toBeTruthy();
  await fireEvent.click(screen.getByRole("button", { name: key("selftest.label") }));
  expect(selftest).toHaveBeenCalledWith({ budgetMs: 3000 });
  expect(await screen.findByText(/240/)).toBeTruthy();
});

// TC-E2E-SET-003
it("offers experimental Vulkan only at the advanced level", async () => {
  mount();
  await adapter();
  const name = key("backend_vulkan");
  expect(screen.queryByText(name)).toBeNull();
  settings.value!.ui.level = "advanced";
  expect(await screen.findByRole("option", { name })).toBeTruthy();
  expect(name).toMatch(/thử nghiệm/i);
});

// TC-INT-SET-004: UI handles the terminal error after core rollback.
it("requires confirmation and reports a fast rollback with the driver guide", async () => {
  render(DialogHost);
  const onclose = vi.fn();
  render(SettingsPage, { onclose });
  const picker = await adapter();
  const apply = screen.getByRole<HTMLButtonElement>("button", { name: key("apply.label") });
  await fireEvent.change(picker, { target: { value: "warp" } });
  await fireEvent.click(apply);
  let dialog = await screen.findByRole("alertdialog");
  await fireEvent.click(within(dialog).getByRole("button", { name: t("common.button.cancel") }));
  expect(select).not.toHaveBeenCalled();

  select.mockImplementation(async () => {
    await emit("job://failed", { jobId: "unrelated", error: { messageKey: "common.error.unknown" } });
    await emit("job://failed", { jobId: "gpu-job", error: { messageKey: "common.error.gpu_unavailable", severity: "error" } });
    return "gpu-job";
  });
  await fireEvent.click(apply);
  dialog = await screen.findByRole("alertdialog");
  await fireEvent.click(within(dialog).getByRole("button", { name: key("apply.label") }));

  await waitFor(() => expect(select).toHaveBeenCalledWith({ adapterId: "warp", backend: "warp" }));
  await waitFor(() => expect(picker.value).toBe("intel"));
  const settingsDialog = screen.getByRole("dialog", { name: t("common.settings.title") });
  const toast = within(settingsDialog).getByText(t("common.error.gpu_unavailable")).closest("[data-toast]")!;
  expect(toast.textContent).toContain(key("driver_hint"));
  const link = within(toast as HTMLElement).getByRole("link");
  expect(link.getAttribute("href")).toBe("guide://12-cau-hoi-thuong-gap#faq-loi");
  const openGuide = vi.fn();
  window.addEventListener("help:open-guide", openGuide, { once: true });
  await fireEvent.click(link);
  expect(onclose).toHaveBeenCalledOnce();
  expect(openGuide).toHaveBeenCalledWith(expect.objectContaining({
    detail: { anchor: "12-cau-hoi-thuong-gap#faq-loi", sourceKey: "common.settings.gpu.driver_guide" },
  }));
  expect(settings.value?.gpu.adapter).toBe("intel");
  expect(save).not.toHaveBeenCalled();
});
