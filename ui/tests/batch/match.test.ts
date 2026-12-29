import axe from "axe-core";
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, waitFor, within } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setLocale, t } from "../../src/lib/i18n";
import { commands, events, type ImageSummary_Serialize, type SyncReport_Serialize } from "../../src/lib/ipc/bindings";
import App from "../../src/App.svelte";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const images: ImageSummary_Serialize[] = Array.from({ length: 4 }, (_, i) => ({
  imageId: `i${i}`, filename: `IMG_${i}.ARW`, kind: "raw", w: 6000, h: 4000,
  rating: 0, flag: null, label: null, hasSidecar: false, edited: false,
  captureTime: null, captureTimeEstimated: false, camera: null, iso: null, thumbEtag: null, errorCode: null,
}));
const report: SyncReport_Serialize = {
  batchId: "batch", ok: 1, skippedCount: 1, failedCount: 0, limitedCount: 0,
  skipped: [{ imageId: "i2", reason: "no_neutral", group: null }], failed: [], limited: [], ms: 1,
};

beforeEach(() => {
  mockConvertFileSrc("windows");
  for (const size of ["offsetWidth", "clientWidth"] as const) vi.spyOn(HTMLElement.prototype, size, "get").mockReturnValue(640);
  for (const size of ["offsetHeight", "clientHeight"] as const) vi.spyOn(HTMLElement.prototype, size, "get").mockReturnValue(800);
  HTMLElement.prototype.scrollTo = () => {};
  HTMLDialogElement.prototype.showModal = function () { this.open = true; };
  HTMLDialogElement.prototype.close = function () { this.open = false; };
  vi.stubGlobal("ResizeObserver", class {
    observe() {}
    unobserve() {}
    disconnect() {}
  });
  for (const event of Object.values(events)) vi.spyOn(event, "listen").mockResolvedValue(() => {});
});

afterEach(async () => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  await setLocale("vi");
});

async function openLibrary() {
  vi.spyOn(commands, "libPickFolder").mockReturnValue(ok({ folderId: "f1", path: "/p" }));
  vi.spyOn(commands, "libScanFolder").mockReturnValue(ok("scan"));
  vi.spyOn(commands, "libListImages").mockReturnValue(ok({ total: images.length, items: images }));
  const view = render(App);
  await fireEvent.click(view.container.querySelector("[data-open-folder]")!);
  await waitFor(() => expect(view.getAllByRole("gridcell")).toHaveLength(4));
  return view;
}

// TC-E2E-BAT-008
it.each(["vi", "en"] as const)("matches the selection, lists skipped images and undoes the batch (%s)", async (locale) => {
  await setLocale(locale);
  const match = vi.spyOn(commands, "batchMatch").mockReturnValue(ok({ jobId: "match", batchId: "batch" }));
  const undo = vi.spyOn(commands, "batchUndo").mockReturnValue(ok({ jobId: "undo", batchId: "undo" }));
  const listeners: Parameters<typeof events.jobDone.listen>[0][] = [];
  vi.mocked(events.jobDone.listen).mockImplementation(async (callback) => {
    listeners.push(callback);
    return () => {};
  });
  const view = await openLibrary();
  const cells = view.getAllByRole("gridcell");
  const button = view.getByRole("button", { name: t("common.batch.dialog.match_title") });
  await fireEvent.click(cells[0]);
  expect(button.getAttribute("aria-disabled")).toBe("true");
  await fireEvent.click(cells[2], { shiftKey: true });
  await fireEvent.click(cells[0], { altKey: true });
  await fireEvent.click(button);
  const panel = view.getByRole("dialog");
  const dialog = within(panel);
  const reference = dialog.getByRole("combobox") as HTMLSelectElement;
  expect(reference.value).toBe("i0");
  expect(Array.from(reference.options, ({ value }) => value)).toEqual(["i0", "i1", "i2"]);
  const [exposure, wb] = dialog.getAllByRole("checkbox") as HTMLInputElement[];
  expect([exposure.checked, wb.checked]).toEqual([true, true]);
  const confirm = dialog.getByRole("button", { name: t("common.button.ok") }) as HTMLButtonElement;
  await fireEvent.click(exposure);
  await fireEvent.click(wb);
  expect(confirm.disabled).toBe(true);
  await fireEvent.click(exposure);
  await fireEvent.change(reference, { target: { value: "i1" } });
  const { violations } = await axe.run(panel, { rules: { "color-contrast": { enabled: false } } });
  expect(violations.filter(({ impact }) => impact === "serious" || impact === "critical")).toEqual([]);
  expect([reference, exposure, wb].map((control) => control.dataset.helpKey))
    .toEqual(["batch.match.reference", "batch.match.use_exposure", "batch.match.use_wb"]);
  await fireEvent.click(confirm);
  expect(match).toHaveBeenCalledWith({ reference: "i1", targets: ["i0", "i2"], exposure: true, wb: false });
  listeners.forEach((listener) => listener({ event: "job://done", id: 1, payload: { jobId: "match", summary: report } }));
  expect(await view.findByText(t("common.batch.report.skipped", { count: 1 }))).toBeTruthy();
  expect(view.getByText(new RegExp(t("common.batch.reason.no_neutral")))).toBeTruthy();
  await fireEvent.click(view.getByRole("button", { name: t("common.batch.report.undo") }));
  expect(undo).toHaveBeenCalledWith("batch");
});

it("keeps a cancelled match undoable", async () => {
  vi.spyOn(commands, "batchMatch").mockReturnValue(ok({ jobId: "match", batchId: "batch" }));
  const undo = vi.spyOn(commands, "batchUndo").mockReturnValue(ok({ jobId: "undo", batchId: "undo" }));
  const listeners: Parameters<typeof events.jobCancelled.listen>[0][] = [];
  vi.mocked(events.jobCancelled.listen).mockImplementation(async (callback) => {
    listeners.push(callback);
    return () => {};
  });
  const view = await openLibrary();
  const cells = view.getAllByRole("gridcell");
  await fireEvent.click(cells[0]);
  await fireEvent.click(cells[1], { shiftKey: true });
  await fireEvent.click(view.getByRole("button", { name: t("common.batch.dialog.match_title") }));
  await fireEvent.click(within(view.getByRole("dialog")).getByRole("button", { name: t("common.button.ok") }));
  await waitFor(() => expect(commands.batchMatch).toHaveBeenCalled());
  listeners.forEach((listener) => listener({ event: "job://cancelled", id: 1, payload: { jobId: "match" } }));
  await fireEvent.keyDown(window, { code: "KeyZ", ctrlKey: true, bubbles: true, cancelable: true });
  await waitFor(() => expect(undo).toHaveBeenCalledWith("batch"));
});
