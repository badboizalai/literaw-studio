import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, waitFor, within } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import App from "../../src/App.svelte";
import { t } from "../../src/lib/i18n";
import { commands, events, type ImageSummary_Serialize } from "../../src/lib/ipc/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

// TC-INT-BAT-006
it("toggles Auto Sync from the toolbar and shortcut, and disables it after selection or folder changes", async () => {
  mockConvertFileSrc("windows");
  for (const size of ["offsetWidth", "offsetHeight", "clientWidth", "clientHeight"] as const) {
    vi.spyOn(HTMLElement.prototype, size, "get").mockReturnValue(640);
  }
  HTMLElement.prototype.scrollTo = () => {};
  vi.stubGlobal("ResizeObserver", class {
    observe() {}
    unobserve() {}
    disconnect() {}
  });
  for (const event of Object.values(events)) vi.spyOn(event, "listen").mockResolvedValue(() => {});

  let folder = "f1";
  vi.spyOn(commands, "libPickFolder").mockImplementation(() => ok({ folderId: folder, path: "/fixtures" }));
  vi.spyOn(commands, "libScanFolder").mockReturnValue(ok("scan"));
  const images: ImageSummary_Serialize[] = ["i1", "i2", "i3"].map((imageId) => ({
    imageId, filename: `${imageId}.ARW`, kind: "raw", w: 6000, h: 4000,
    rating: 0, flag: null, label: null, hasSidecar: false, edited: false, captureTime: null,
    captureTimeEstimated: false, camera: null, iso: null, thumbEtag: null, errorCode: null,
  }));
  vi.spyOn(commands, "libListImages").mockReturnValue(ok({ total: images.length, items: images }));
  vi.spyOn(commands, "batchAutoSyncGet").mockReturnValue(ok({
    enabled: true, primary: "old", targets: 1, groups: ["tone"],
  }));
  const set = vi.spyOn(commands, "batchAutoSyncSet").mockImplementation((enabled, primary, targets) =>
    ok({ enabled, primary: primary ?? null, targets: targets?.length ?? 0, groups: ["tone"] }));

  const view = render(App);
  await waitFor(() => expect(set).toHaveBeenCalledWith(false, null, null, null));
  const open = view.container.querySelector<HTMLElement>("[data-open-folder]")!;
  await fireEvent.click(open);
  const cells = await view.findAllByRole("gridcell");
  const toggle = view.getByRole("switch", { name: t("batch.autosync.toggle.label") });
  expect(toggle.getAttribute("aria-disabled")).toBe("true");

  const status = within(view.container.querySelector<HTMLElement>('[data-region="status"]')!);
  const labeled = (count: number) => t("common.batch.autosync_targets", { count });

  await fireEvent.click(cells[0]);
  await fireEvent.click(cells[2], { shiftKey: true });
  await fireEvent.click(cells[0], { altKey: true });
  await fireEvent.click(toggle);
  await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("true"));
  expect(set).toHaveBeenLastCalledWith(true, "i1", ["i2", "i3"], null);
  expect(status.getByText(labeled(2))).toBeTruthy();

  await fireEvent.click(cells[1], { altKey: true });
  await waitFor(() => expect(set).toHaveBeenLastCalledWith(true, "i2", ["i1", "i3"], null));
  await fireEvent.click(cells[1]);
  await waitFor(() => expect(set).toHaveBeenLastCalledWith(false, null, null, null));
  expect(status.queryByText(labeled(2))).toBeNull();

  await fireEvent.click(cells[2], { ctrlKey: true });
  await waitFor(() => expect(toggle.getAttribute("aria-disabled")).toBe("false"));
  await fireEvent.keyDown(window, { code: "KeyS", ctrlKey: true, altKey: true, shiftKey: true, bubbles: true });
  await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("true"));
  folder = "f2";
  await fireEvent.click(open);
  await waitFor(() => expect(set).toHaveBeenLastCalledWith(false, null, null, null));
  expect(toggle.getAttribute("aria-checked")).toBe("false");
});
