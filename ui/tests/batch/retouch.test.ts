import { cleanup, fireEvent, render, within } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import CopyGroupsDialog from "../../src/lib/batch/CopyGroupsDialog.svelte";
import SyncReportToast from "../../src/lib/batch/SyncReportToast.svelte";
import { initialGroups } from "../../src/lib/batch/store.svelte";
import { setLocale, t } from "../../src/lib/i18n";
import { commands, events, type SyncReport_Serialize } from "../../src/lib/ipc/bindings";
import BatchControls from "../../src/lib/library/BatchControls.svelte";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () { this.open = true; };
  HTMLDialogElement.prototype.close = function () { this.open = false; };
  for (const event of Object.values(events)) vi.spyOn(event, "listen").mockResolvedValue(() => {});
});

afterEach(async () => {
  cleanup();
  vi.restoreAllMocks();
  await setLocale("vi");
});

// TC-INT-BAT-010
it("remembers retouch, discloses the lip exclusion and submits Amount in both locales", async () => {
  expect(initialGroups(undefined)).not.toContain("retouch");
  expect(initialGroups(["retouch"])).toEqual(["retouch"]);
  for (const locale of ["vi", "en"] as const) {
    await setLocale(locale);
    const onconfirm = vi.fn(async () => 0);
    const view = render(CopyGroupsDialog, {
      mode: "sync", initial: ["tone"], targets: 2, busy: false,
      onconfirm, onclose: () => {},
    });
    const note = view.getByText(t("common.batch.dialog.retouch_scope"));
    expect(note.textContent).toMatch(locale === "vi" ? /màu môi/i : /lip color/i);
    expect(view.queryByRole("slider")).toBeNull();
    await fireEvent.click(view.getByRole("checkbox", { name: t("batch.group.retouch.label") }));
    const amount = view.getByRole("slider", { name: t("batch.retouch.amount_scale.label") }) as HTMLInputElement;
    expect(amount.value).toBe("100");
    expect(amount.min).toBe("0");
    expect(amount.max).toBe("150");
    await fireEvent.input(amount, { target: { value: "120" } });
    await fireEvent.click(view.getByRole("button", { name: t("common.button.ok") }));
    expect(onconfirm).toHaveBeenCalledWith(["tone", "retouch"], 1.2);
    view.unmount();
  }
});

// TC-INT-BAT-010
it("forwards retouchScale through BatchControls and renders retouch skip reasons", async () => {
  const sync = vi.spyOn(commands, "batchSync").mockReturnValue(ok({ jobId: "sync-1", batchId: "sync-1" }));
  const view = render(BatchControls, {
    selection: { primary: "i0", ids: new Set(["i0", "i1", "i2"]), anchor: 0, focus: 0 },
    fail: vi.fn(),
    nameOf: (id) => `IMG_${id}.ARW`,
  });
  await fireEvent.click(view.getByRole("button", { name: t("batch.sync.settings.label") }));
  const dialog = within(view.getByRole("dialog"));
  await fireEvent.click(dialog.getByRole("checkbox", { name: t("batch.group.retouch.label") }));
  const slider = dialog.getByRole("slider", { name: t("batch.retouch.amount_scale.label") }) as HTMLInputElement;
  await fireEvent.input(slider, { target: { value: "80" } });
  await fireEvent.click(dialog.getByRole("button", { name: t("common.button.ok") }));
  expect(sync).toHaveBeenCalledWith({
    source: "i0",
    targets: ["i1", "i2"],
    groups: ["tone", "color", "look", "detail", "effects", "wb", "optics", "retouch"],
    liquifyConfirmed: false,
    retouchScale: 0.8,
  });
  view.unmount();

  const report: SyncReport_Serialize = {
    batchId: "b1",
    ok: 2,
    skippedCount: 2,
    failedCount: 0,
    limitedCount: 1,
    skipped: [
      { imageId: "i1", reason: "blemish_unsupported", group: "retouch" },
      { imageId: "i2", reason: "face_analysis_unavailable", group: "retouch" },
    ],
    failed: [],
    limited: ["i1"],
    ms: 4,
  };
  for (const locale of ["vi", "en"] as const) {
    await setLocale(locale);
    const toast = render(SyncReportToast, {
      report,
      busy: false,
      dismiss: () => {},
      nameOf: (id) => `IMG_${id}.ARW`,
    });
    expect(toast.getByText(t("common.batch.report.limited", { count: 1 }))).toBeTruthy();
    expect(toast.container.textContent).toContain(t("common.batch.reason.blemish_unsupported"));
    expect(toast.container.textContent).toContain(t("common.batch.reason.face_analysis_unavailable"));
    toast.unmount();
  }
});
