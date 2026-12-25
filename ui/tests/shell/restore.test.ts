// TC-UNIT-SHELL-015 & TC-INT-IPC-010: RestoreSessionDialog and webview reload resync (AC-U01-19, AC-U01-20).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import RestoreSessionDialog from "../../src/lib/shell/hosts/RestoreSessionDialog.svelte";
import {
  checkPendingRestore,
  clearUiSnapshot,
  resyncAfterReload,
  saveUiSnapshot,
  toBasename,
} from "../../src/lib/shell/stores/resync";
import viJson from "../../../locales/vi.json";

const dialog = () => document.querySelector<HTMLElement>('[role="alertdialog"]');
const buttons = () => [...dialog()!.querySelectorAll("button")];
const press = (key: string, init: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement ?? document.body, { key, ...init });

beforeEach(() => {
  clearUiSnapshot();
});

afterEach(() => {
  cleanup();
  clearUiSnapshot();
});

describe("TC-UNIT-SHELL-015 restore session", () => {
  it("resolves basenames via lib_get_summary and strips any directory prefix", async () => {
    const getSummary = vi.fn().mockResolvedValue({
      status: "ok",
      data: [
        { imageId: "id_1", filename: "D:\\Ảnh cưới\\IMG_0001.RAF" },
        { imageId: "id_2", filename: "/home/user/photos/IMG_0002.ARW" },
      ],
    });

    const pending = await checkPendingRestore(
      { clean_exit: false, open_images: ["id_1", "id_2"], module: "retouch" },
      { getSummary },
    );

    expect(getSummary).toHaveBeenCalledWith(["id_1", "id_2"]);
    expect(pending).toEqual({
      module: "retouch",
      items: [
        { imageId: "id_1", basename: "IMG_0001.RAF" },
        { imageId: "id_2", basename: "IMG_0002.ARW" },
      ],
    });
    expect(toBasename("C:\\secret\\dir\\RAW_9.CR3")).toBe("RAW_9.CR3");
  });

  it("returns null when clean_exit is true and no crashPending", async () => {
    const getSummary = vi.fn();
    const pending = await checkPendingRestore(
      { clean_exit: true, open_images: ["id_1"], module: "edit" },
      { getSummary },
    );
    expect(pending).toBeNull();
    expect(getSummary).not.toHaveBeenCalled();
  });

  it("renders basenames only, traps focus, reopens on Primary and dismisses on Cancel/Esc", async () => {
    const onReopen = vi.fn();
    const onDismiss = vi.fn();
    const items = [
      { imageId: "id_1", basename: "D:\\Ảnh cưới\\IMG_0001.RAF" },
      { imageId: "id_2", basename: "IMG_0002.ARW" },
    ];

    render(RestoreSessionDialog, {
      props: { items, onReopen, onDismiss },
    });

    const dlg = dialog();
    expect(dlg).not.toBeNull();
    expect(dlg!.textContent).toContain(viJson.common.shell.restore_session.title);
    expect(dlg!.textContent).toContain("IMG_0001.RAF");
    expect(dlg!.textContent).toContain("IMG_0002.ARW");
    // Must never display full path.
    expect(dlg!.textContent).not.toContain("D:\\");
    expect(dlg!.textContent).not.toContain("Ảnh cưới");

    const [reopenBtn, dismissBtn] = buttons();
    expect(reopenBtn.textContent).toBe(viJson.common.shell.restore_session.reopen);
    expect(dismissBtn.textContent).toBe(viJson.common.shell.restore_session.dismiss);
    expect(document.activeElement).toBe(reopenBtn);

    // Focus trap cycles between buttons.
    await press("Tab");
    expect(document.activeElement).toBe(dismissBtn);
    await press("Tab");
    expect(document.activeElement).toBe(reopenBtn);

    // Primary button triggers reopen.
    await fireEvent.click(reopenBtn);
    expect(onReopen).toHaveBeenCalledTimes(1);
    expect(onDismiss).not.toHaveBeenCalled();

    // Escape triggers dismiss.
    await press("Escape");
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });
});

describe("TC-INT-IPC-010 webview reload resync", () => {
  it("restores module, level, sessionId and params via app_get_state after reload", async () => {
    saveUiSnapshot({
      module: "retouch",
      level: "advanced",
      activeSessionId: "s-42",
    });

    const appGetState = vi.fn().mockResolvedValue({
      status: "ok",
      data: {
        openSessions: [{ sessionId: "s-42", imageId: "img_42", paramsVersion: 20 }],
        runningJobs: [],
        safeMode: false,
      },
    });
    const devGetParams = vi.fn().mockResolvedValue({
      status: "ok",
      data: {
        params: { tone: { shadows: 25 } },
        paramsVersion: 20,
        sourceKind: "raw",
      },
    });

    const restored = await resyncAfterReload({ appGetState, devGetParams });

    expect(appGetState).toHaveBeenCalledTimes(1);
    expect(devGetParams).toHaveBeenCalledWith("s-42");
    expect(restored.module).toBe("retouch");
    expect(restored.level).toBe("advanced");
    expect(restored.activeSessionId).toBe("s-42");
    expect(restored.openSessions).toEqual([
      { sessionId: "s-42", imageId: "img_42", paramsVersion: 20 },
    ]);
    expect(restored.paramsBySession["s-42"]).toEqual({
      params: { tone: { shadows: 25 } },
      paramsVersion: 20,
      sourceKind: "raw",
    });
  });

  it("falls back to first open session if saved activeSessionId is gone", async () => {
    saveUiSnapshot({
      module: "edit",
      level: "basic",
      activeSessionId: "s-stale",
    });

    const appGetState = vi.fn().mockResolvedValue({
      status: "ok",
      data: {
        openSessions: [{ sessionId: "s-99", imageId: "img_99", paramsVersion: 3 }],
        runningJobs: [],
        safeMode: false,
      },
    });
    const devGetParams = vi.fn().mockResolvedValue({
      status: "ok",
      data: { params: {}, paramsVersion: 3, sourceKind: "raw" },
    });

    const restored = await resyncAfterReload({ appGetState, devGetParams });
    expect(restored.activeSessionId).toBe("s-99");
  });
});
