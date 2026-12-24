// TC-E2E-LIB-006 (component part): offline banner, F5 and refocus refresh (AC-U02-18, -19).
import { cleanup, render } from "@testing-library/svelte";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import viJson from "../../../../locales/vi.json";
import OfflineBanner from "./OfflineBanner.svelte";

let gone = false;
let refreshed = 0;

const flush = async () => {
  await new Promise((r) => setTimeout(r));
  await tick();
};
const banner = () => document.querySelector("[data-offline-banner]");

beforeEach(async () => {
  gone = false;
  refreshed = 0;
  mockIPC(
    (cmd) => {
      if (cmd !== "lib_refresh") return null;
      refreshed++;
      if (gone) throw { code: "E_NOT_FOUND", messageKey: "common.error.not_found" };
      return { added: 0, removed: 0, changed: 0 };
    },
    { shouldMockEvents: true },
  );
  render(OfflineBanner, { folderId: "f1" });
  await flush();
});
afterEach(async () => {
  cleanup();
  await flush();
  clearMocks();
  vi.restoreAllMocks();
});

describe("TC-E2E-LIB-006 offline banner", () => {
  it("shows on the offline event and leaves after a successful retry", async () => {
    expect(banner()).toBeNull();
    await emit("lib://changed", { folderId: "other", reason: "offline", imageIds: [] });
    await flush();
    expect(banner()).toBeNull();
    await emit("lib://changed", { folderId: "f1", reason: "offline", imageIds: [] });
    await flush();
    expect(banner()?.textContent).toContain(viJson.library.status.offline.label);
    banner()?.querySelector("button")?.click();
    await flush();
    expect(banner()).toBeNull();
  });

  it("refreshes on F5 and shows the banner when the folder is gone", async () => {
    gone = true;
    const f5 = new KeyboardEvent("keydown", { key: "F5", cancelable: true });
    window.dispatchEvent(f5);
    await flush();
    expect(f5.defaultPrevented).toBe(true);
    expect(banner()).not.toBeNull();
  });

  it("refreshes on focus only after 2 s away", async () => {
    const now = vi.spyOn(Date, "now").mockReturnValue(0);
    const before = refreshed;
    window.dispatchEvent(new Event("blur"));
    now.mockReturnValue(1999);
    window.dispatchEvent(new Event("focus"));
    await flush();
    expect(refreshed).toBe(before);
    window.dispatchEvent(new Event("blur"));
    now.mockReturnValue(4000);
    window.dispatchEvent(new Event("focus"));
    await flush();
    expect(refreshed).toBe(before + 1);
  });
});
