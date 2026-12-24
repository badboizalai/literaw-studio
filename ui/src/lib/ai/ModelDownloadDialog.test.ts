// TC-UNIT-AIRT-008: consent before download, focus trap, progress, offline import (AC-M02-04).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import en from "../../../../locales/en.json";
import viJson from "../../../../locales/vi.json";
import { setLocale } from "../i18n";
import ModelDownloadDialog from "./ModelDownloadDialog.svelte";

let calls: [string, unknown][];
let pickFile: ReturnType<typeof vi.fn<() => Promise<string | null>>>;

const flush = async () => {
  await new Promise((r) => setTimeout(r));
  await tick();
};
const send = async (event: string, payload: object) => {
  await emit(event, payload);
  await flush();
};
const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]');
const button = (name: string) => [...dialog()!.querySelectorAll("button")].find((b) => b.textContent === name)!;
const click = async (name: string) => {
  await fireEvent.click(button(name));
  await flush();
};
const called = (cmd: string) => calls.filter((c) => c[0] === cmd);
const vi_ = viJson.common.dialog.model_download;

const required = (over: object = {}) =>
  send("ai://model-required", {
    modelId: "selfie_multiclass",
    sizeBytes: 16 * 1024 * 1024 + 512 * 1024,
    license: { code: "Apache-2.0", weights: "MIT", dataset: "CC-BY-4.0" },
    attribution: "Google",
    offline: false,
    ...over,
  });

beforeEach(async () => {
  calls = [];
  pickFile = vi.fn(async () => "/packs/models.zip");
  mockIPC(
    (cmd, args) => {
      calls.push([cmd, args]);
      if (cmd === "ai_model_download") return "j_1";
      if (cmd === "ai_model_import_offline") return { modelIds: ["selfie_multiclass"] };
      return null;
    },
    { shouldMockEvents: true },
  );
  render(ModelDownloadDialog, { pickFile });
  await flush();
});
afterEach(async () => {
  cleanup();
  await flush();
  clearMocks();
  await setLocale("vi");
});

describe("TC-UNIT-AIRT-008 model download dialog", () => {
  it("shows name, size, three licences and the privacy sentence, without downloading", async () => {
    expect(dialog()).toBeNull();
    await required();
    const text = dialog()!.textContent;
    for (const part of ["selfie_multiclass", "16,5 MB", "Apache-2.0", "MIT", "CC-BY-4.0", "Google", vi_.privacy])
      expect(text).toContain(part);
    const described = dialog()!.getAttribute("aria-describedby")!;
    expect(document.getElementById(described)!.textContent).toBe(vi_.privacy);
    expect(called("ai_model_download")).toEqual([]);

    await setLocale("en");
    await tick();
    expect(dialog()!.textContent).toContain("16.5 MB");
    expect(dialog()!.textContent).toContain(en.common.dialog.model_download.privacy);
  });

  it("downloads only after Download, once, reports progress and closes on model-ready", async () => {
    await required();
    await click(vi_.download);
    await click(vi_.download);
    expect(called("ai_model_download")).toEqual([["ai_model_download", { modelId: "selfie_multiclass" }]]);
    await send("job://progress", { jobId: "j_1", kind: "download", done: 25, total: 100, current: "selfie_multiclass" });
    const bar = dialog()!.querySelector('[role="progressbar"]')!;
    expect(bar.getAttribute("aria-valuenow")).toBe("25");
    await send("ai://model-ready", { modelId: "selfie_multiclass", version: "1" });
    expect(dialog()).toBeNull();
  });

  it("allows a retry after a failed job", async () => {
    await required();
    await click(vi_.download);
    const error = { code: "E_MODEL_DOWNLOAD", messageKey: "common.error.model_download", severity: "error" };
    await send("job://failed", { jobId: "j_1", error, imageId: null });
    await click(vi_.download);
    expect(called("ai_model_download")).toHaveLength(2);
  });

  it("traps focus, starting on Cancel; Escape cancels the job and restores focus", async () => {
    await send("ai://model-ready", { modelId: "other", version: "1" });
    const opener = document.body.appendChild(document.createElement("button"));
    opener.focus();
    await required();
    const press = (key: string, shiftKey = false) => fireEvent.keyDown(document.activeElement!, { key, shiftKey });
    expect(document.activeElement).toBe(button(vi_.cancel));
    const all = [...dialog()!.querySelectorAll("button")];
    for (let i = 0; i < all.length; i++) {
      await press("Tab");
      expect(all).toContain(document.activeElement);
    }
    expect(document.activeElement).toBe(button(vi_.cancel));
    await press("Tab", true);
    expect(all).toContain(document.activeElement);

    await click(vi_.download);
    await press("Escape");
    await flush();
    expect(called("job_cancel")).toEqual([["job_cancel", { jobId: "j_1" }]]);
    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });

  it("offers only the offline import when air-gapped", async () => {
    await required({ offline: true });
    expect(button(vi_.download)).toBeUndefined();
    expect(dialog()!.textContent).toContain(viJson.common.error.network_off);
    await click(vi_.import_offline);
    expect(called("ai_model_import_offline")).toEqual([["ai_model_import_offline", { path: "/packs/models.zip" }]]);
    expect(dialog()).toBeNull();
  });

  it("stays open when the file picker is dismissed", async () => {
    pickFile.mockResolvedValue(null);
    await required();
    await click(vi_.import_offline);
    expect(called("ai_model_import_offline")).toEqual([]);
    expect(dialog()).not.toBeNull();
  });
});
