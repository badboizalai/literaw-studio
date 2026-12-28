import axe from "axe-core";
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, waitFor, within } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { t, setLocale } from "../../src/lib/i18n";
import { commands, events, type ImageSummary_Serialize, type SyncReport_Serialize } from "../../src/lib/ipc/bindings";
import App from "../../src/App.svelte";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const images: ImageSummary_Serialize[] = Array.from({ length: 20 }, (_, i) => ({
  imageId: `i${i}`, filename: `IMG_${i}.ARW`, kind: "raw", w: 6000, h: 4000,
  rating: 0, flag: null, label: null, hasSidecar: false, edited: false,
  captureTime: null, captureTimeEstimated: false, camera: null, iso: null, thumbEtag: null, errorCode: null,
}));
const report: SyncReport_Serialize = {
  batchId: "batch", ok: 19, skippedCount: 1, failedCount: 0, limitedCount: 0,
  skipped: [{ imageId: "i0", reason: "edited_after_batch", group: null }], failed: [], limited: [], ms: 1,
};
const key = (code: string, mods: KeyboardEventInit = {}, node: HTMLElement | Window = window) =>
  fireEvent.keyDown(node, { code, bubbles: true, cancelable: true, ...mods });

beforeEach(() => {
  mockConvertFileSrc("windows");
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(640);
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(640);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(800);
  HTMLElement.prototype.scrollTo = () => {};
  HTMLDialogElement.prototype.showModal = function () { this.open = true; };
  HTMLDialogElement.prototype.close = function () { this.open = false; };
  HTMLElement.prototype.showPopover = function () { this.dataset.popoverOpen = ""; };
  HTMLElement.prototype.hidePopover = function () { delete this.dataset.popoverOpen; };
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
  await waitFor(() => expect(view.getAllByRole("gridcell")).toHaveLength(20));
  return view;
}

// TC-E2E-BAT-002
it("changes the primary image by mouse and keyboard without dropping 20 selected images", async () => {
  const view = await openLibrary();
  const grid = view.getByRole("grid");
  const cells = view.getAllByRole("gridcell");
  await fireEvent.click(cells[0]);
  await fireEvent.click(cells[19], { shiftKey: true });
  await fireEvent.click(cells[4], { altKey: true });
  expect(cells[4].getAttribute("aria-label")).toBe(t("common.batch.primary_description", { name: images[4].filename }));
  await key("ArrowRight", { ctrlKey: true }, grid);
  await key("Enter", { altKey: true }, grid);
  expect(cells[5].getAttribute("aria-label")).toBe(t("common.batch.primary_description", { name: images[5].filename }));
  expect(grid.querySelectorAll('[aria-selected="true"]')).toHaveLength(20);
});

// TC-UNIT-BAT-003
// TC-UNIT-BAT-006
it("shows only implemented groups and labels controls in both locales", async () => {
  for (const locale of ["vi", "en"] as const) {
    await setLocale(locale);
    const view = await openLibrary();
    await fireEvent.contextMenu(view.getAllByRole("gridcell")[0]);
    const menu = view.container.querySelector<HTMLElement>("[data-popover-open]")!;
    await fireEvent.click(menu.querySelector("button")!);
    const panel = view.getByRole("dialog");
    const dialog = within(panel);
    const groups = dialog.getAllByRole("checkbox") as HTMLInputElement[];
    expect(groups.map((group) => group.checked)).toEqual([true, true, true, true, true, true, true, false, false, false]);
    expect(dialog.queryByRole("checkbox", { name: /retouch|liquify|làm đẹp|tạo dáng|heal/i })).toBeNull();
    expect(groups.every((group) => group.dataset.helpKey && !group.labels?.[0]?.textContent?.includes("⟦"))).toBe(true);
    const { violations } = await axe.run(panel, { rules: { "color-contrast": { enabled: false } } });
    expect(violations.filter(({ impact }) => impact === "serious" || impact === "critical")).toEqual([]);
    view.unmount();
  }
});

// TC-E2E-BAT-003
it("uses copy, paste, sync and undo shortcuts in the Library with no person grouping", async () => {
  const copy = vi.spyOn(commands, "batchCopy").mockImplementation((_imageId, groups) =>
    ok({ groups, paths: 1, skippedMasks: groups.includes("masks") ? 1 : 0 }),
  );
  const paste = vi.spyOn(commands, "batchPaste").mockImplementation(() => {
    done("paste"); // The terminal event can arrive before the invoke reply.
    return ok({ jobId: "paste", batchId: "batch" });
  });
  const sync = vi.spyOn(commands, "batchSync").mockReturnValue(ok({ jobId: "sync", batchId: "batch" }));
  const undo = vi.spyOn(commands, "batchUndo").mockReturnValue(ok({ jobId: "undo", batchId: "undo" }));
  const listeners: Parameters<typeof events.jobDone.listen>[0][] = [];
  vi.mocked(events.jobDone.listen).mockImplementation(async (callback) => {
    listeners.push(callback);
    return () => {};
  });
  const done = (id: string) => listeners.forEach((listener) => listener({ event: "job://done", id: 1, payload: { jobId: id, summary: report } }));
  const view = await openLibrary();
  const cells = view.getAllByRole("gridcell");
  expect(view.queryByText(/Nhóm theo người|Group by person/i)).toBeNull();
  expect(Object.keys(commands).filter((name) => /^face(Group|Consent|Data|Crop)/.test(name))).toEqual([]);
  await fireEvent.click(cells[0]);
  await key("KeyC", { ctrlKey: true, shiftKey: true });
  let dialog = within(view.getByRole("dialog"));
  const groups = dialog.getAllByRole("checkbox") as HTMLInputElement[];
  for (const group of groups.slice(1)) if (group.checked) await fireEvent.click(group);
  await fireEvent.click(groups[9]);
  await fireEvent.click(dialog.getByRole("button", { name: t("common.button.ok") }));
  expect(copy).toHaveBeenCalledWith("i0", ["tone", "masks"]);
  expect(await dialog.findByText(t("common.batch.dialog.skipped_masks", { count: 1 }))).toBeTruthy();
  await fireEvent.click(dialog.getByRole("button", { name: t("common.button.close") }));
  await fireEvent.click(cells[1]);
  await key("KeyV", { ctrlKey: true, shiftKey: true });
  expect(paste).toHaveBeenCalledWith({ targets: ["i1"], liquifyConfirmed: false });
  await waitFor(() => expect(view.getByText(t("common.batch.report.skipped", { count: 1 }))).toBeTruthy());
  await key("KeyZ", { ctrlKey: true });
  expect(undo).toHaveBeenCalledWith("batch");
  done("undo");
  await fireEvent.click(cells[0], { ctrlKey: true });
  await key("KeyS", { ctrlKey: true, shiftKey: true });
  dialog = within(view.getByRole("dialog"));
  expect((dialog.getAllByRole("checkbox") as HTMLInputElement[]).filter((box) => box.checked).map((box) => box.value)).toEqual(["tone", "masks"]);
  await fireEvent.click(dialog.getByRole("button", { name: t("common.button.ok") }));
  expect(sync).toHaveBeenCalledWith({ source: "i0", targets: ["i1"], groups: ["tone", "masks"], liquifyConfirmed: false });
  done("sync");
  await fireEvent.click(await view.findByRole("button", { name: t("common.batch.report.undo") }));
  expect(undo).toHaveBeenCalledTimes(2);
});
