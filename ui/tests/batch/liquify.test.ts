import axe from "axe-core";
import { cleanup, fireEvent, render, waitFor, within } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { initialGroups } from "../../src/lib/batch/store.svelte";
import { setLocale, t } from "../../src/lib/i18n";
import { commands, events, type SyncReport_Serialize } from "../../src/lib/ipc/bindings";
import BatchControls from "../../src/lib/library/BatchControls.svelte";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const liquifyProbeError = (images: number, faces: number, level: number) =>
  Promise.resolve({
    status: "error" as const,
    error: {
      code: "E_INVALID_ARG" as const,
      messageKey: "common.error.invalid_arg",
      params: { path: "groups", images, faces, level },
      severity: "warning" as const,
      recoverable: true,
    },
  });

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

// TC-E2E-BAT-001
it("shows liquify confirmation with 4 images / 4 faces, cancels cleanly, and applies on confirm in both locales", async () => {
  expect(initialGroups(undefined)).not.toContain("liquify");
  expect(initialGroups(["tone", "liquify"])).toEqual(["tone", "liquify"]);

  const syncReport: SyncReport_Serialize = {
    batchId: "sync-liq",
    ok: 6,
    skippedCount: 2,
    failedCount: 0,
    limitedCount: 1,
    skipped: [
      { imageId: "i5", reason: "no_face", group: "liquify" },
      { imageId: "i6", reason: "ambiguous_face", group: "liquify" },
    ],
    failed: [],
    limited: ["i1"],
    ms: 8,
  };

  for (const locale of ["vi", "en"] as const) {
    await setLocale(locale);
    const listeners: Parameters<typeof events.jobDone.listen>[0][] = [];
    vi.mocked(events.jobDone.listen).mockImplementation(async (callback) => {
      listeners.push(callback);
      return () => {};
    });
    const emitDone = (jobId: string) =>
      listeners.forEach((listener) =>
        listener({ event: "job://done", id: 1, payload: { jobId, summary: syncReport } }),
      );

    const sync = vi.spyOn(commands, "batchSync").mockImplementation((request) => {
      if (!request.liquifyConfirmed) return liquifyProbeError(4, 4, 40);
      emitDone("sync-liq");
      return ok({ jobId: "sync-liq", batchId: "sync-liq" });
    });
    sync.mockClear();

    const fail = vi.fn();
    const view = render(BatchControls, {
      selection: {
        primary: "i0",
        ids: new Set(["i0", "i1", "i2", "i3", "i4", "i5", "i6"]),
        anchor: 0,
        focus: 0,
      },
      fail,
      nameOf: (id) => `IMG_${id}.ARW`,
    });

    // Open Sync dialog -> liquify is unchecked by default -> check it and submit.
    await fireEvent.click(view.getByRole("button", { name: t("batch.sync.settings.label") }));
    const groupsDialog = within(view.getByRole("dialog"));
    const liquifyBox = groupsDialog.getByRole("checkbox", {
      name: t("batch.group.liquify.label"),
    }) as HTMLInputElement;
    expect(liquifyBox.checked).toBe(false);
    expect(liquifyBox.dataset.helpKey).toBe("batch.group.liquify");
    await fireEvent.click(liquifyBox);
    await fireEvent.click(groupsDialog.getByRole("button", { name: t("common.button.ok") }));

    // Confirmation dialog appears with "4 ảnh / 4 mặt" (vi) or "4 images / 4 faces" (en) and level 40/100.
    const confirmPanel = await view.findByRole("dialog");
    expect(sync).toHaveBeenCalledTimes(1);
    expect(sync).toHaveBeenLastCalledWith(
      expect.objectContaining({
        source: "i0",
        targets: ["i1", "i2", "i3", "i4", "i5", "i6"],
        liquifyConfirmed: false,
      }),
    );
    expect(confirmPanel.textContent).toContain(locale === "vi" ? "4 ảnh / 4 mặt" : "4 images / 4 faces");
    expect(confirmPanel.textContent).toContain("40/100");
    const { violations } = await axe.run(confirmPanel, { rules: { "color-contrast": { enabled: false } } });
    expect(violations.filter(({ impact }) => impact === "serious" || impact === "critical")).toEqual([]);

    // Cancelling leaves everything untouched and emits no error.
    await fireEvent.click(within(confirmPanel).getByRole("button", { name: t("common.button.cancel") }));
    expect(view.queryByRole("dialog")).toBeNull();
    expect(sync).toHaveBeenCalledTimes(1);
    expect(fail).not.toHaveBeenCalled();

    // Open Sync again, tick liquify, confirm -> runs batchSync with liquifyConfirmed: true.
    await fireEvent.click(view.getByRole("button", { name: t("batch.sync.settings.label") }));
    const secondGroups = within(view.getByRole("dialog"));
    await fireEvent.click(secondGroups.getByRole("checkbox", { name: t("batch.group.liquify.label") }));
    await fireEvent.click(secondGroups.getByRole("button", { name: t("common.button.ok") }));
    const secondConfirm = await view.findByRole("dialog");
    await fireEvent.click(
      within(secondConfirm).getByRole("button", { name: t("common.batch.liquify_confirm.confirm") }),
    );

    await waitFor(() =>
      expect(sync).toHaveBeenCalledWith(
        expect.objectContaining({
          source: "i0",
          targets: ["i1", "i2", "i3", "i4", "i5", "i6"],
          liquifyConfirmed: true,
        }),
      ),
    );
    expect(await view.findByText(t("common.batch.report.ok", { count: 6 }))).toBeTruthy();
    expect(view.container.textContent).toContain("IMG_i5.ARW");
    expect(view.container.textContent).toContain(t("batch.group.liquify.label"));
    expect(view.container.textContent).toContain(t("common.batch.reason.no_face"));
    expect(view.container.textContent).toContain("IMG_i6.ARW");
    expect(view.container.textContent).toContain(t("common.batch.reason.ambiguous_face"));
    expect(fail).not.toHaveBeenCalled();
    view.unmount();
  }
});

// TC-E2E-BAT-001
it("prompts for confirmation when pasting a clipboard that includes liquify", async () => {
  const copy = vi
    .spyOn(commands, "batchCopy")
    .mockReturnValue(ok({ groups: ["tone", "liquify"], paths: 2, skippedMasks: 0 }));
  const paste = vi.spyOn(commands, "batchPaste").mockImplementation((request) => {
    if (!request.liquifyConfirmed) return liquifyProbeError(2, 2, 25);
    return ok({ jobId: "paste-liq", batchId: "paste-liq" });
  });
  const fail = vi.fn();
  const view = render(BatchControls, {
    selection: {
      primary: "i0",
      ids: new Set(["i0", "i1", "i2"]),
      anchor: 0,
      focus: 0,
    },
    fail,
    nameOf: (id) => `IMG_${id}.ARW`,
  });

  await fireEvent.click(view.getByRole("button", { name: t("common.menu.edit.copy_settings") }));
  const dialog = within(view.getByRole("dialog"));
  await fireEvent.click(dialog.getByRole("checkbox", { name: t("batch.group.liquify.label") }));
  await fireEvent.click(dialog.getByRole("button", { name: t("common.button.ok") }));
  await waitFor(() => expect(copy).toHaveBeenCalled());

  await fireEvent.click(view.getByRole("button", { name: t("common.menu.edit.paste_settings") }));
  const confirmPanel = await view.findByRole("dialog");
  expect(paste).toHaveBeenCalledWith({ targets: ["i0", "i1", "i2"], liquifyConfirmed: false });
  expect(confirmPanel.textContent).toContain("2 ảnh / 2 mặt");
  expect(confirmPanel.textContent).toContain("25/100");
  await fireEvent.click(
    within(confirmPanel).getByRole("button", { name: t("common.batch.liquify_confirm.confirm") }),
  );
  await waitFor(() =>
    expect(paste).toHaveBeenCalledWith({ targets: ["i0", "i1", "i2"], liquifyConfirmed: true }),
  );
  expect(fail).not.toHaveBeenCalled();
});
