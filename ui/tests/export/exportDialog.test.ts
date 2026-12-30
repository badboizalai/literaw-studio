// Export dialog at component level (jsdom): the browser E2E run belongs to T-P12-15.
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import presetFile from "../../../crates/literaw-app/resources/export-presets.default.json";
import en from "../../../locales/en.json";
import viJson from "../../../locales/vi.json";
import ExportDialog from "../../src/lib/export/ExportDialog.svelte";
import { helpRegistry } from "../../src/lib/help/registry.svelte";
import { setLocale } from "../../src/lib/i18n";
import type { ExportSettings_Serialize as Settings, PresetEntry_Serialize as Preset } from "../../src/lib/ipc/bindings";
import { LiteRawError } from "../../src/lib/ipc/client";
import { ipcError, mockInvoke } from "../../src/lib/ipc/mock";
import AppShell from "../../src/lib/shell/AppShell.svelte";

type Args = { imageIds: string[]; imageId: string; settings: Settings };

const EXT = { jpeg: "jpg", tiff: "tif", png: "png", avif: "avif" };
let estimates: Args[] = [];
let lowSpace: { needBytes: number; freeBytes: number } | null = null;
let presets: Preset[] = [];
/** Overrides the reply of both preview commands. */
let fail: (() => never) | null = null;

beforeEach(() => {
  vi.useFakeTimers();
  estimates = [];
  lowSpace = null;
  fail = null;
  presets = structuredClone(presetFile.presets) as unknown as Preset[];
  mockInvoke({
    app_get_state: () => ({
      openSessions: ["a", "b", "b"].map((imageId, i) => ({ sessionId: `s${i}`, imageId, paramsVersion: 0 })),
      runningJobs: [],
      safeMode: false,
    }),
    exp_estimate: (a) => {
      fail?.();
      estimates.push(a as Args);
      const { format } = (a as Args).settings;
      return { bytes: format.kind === "jpeg" ? format.quality * 2 ** 20 : 300 * 2 ** 20, seconds: 90, lowSpace };
    },
    exp_preview_name: (a) => {
      fail?.();
      return { name: `DSC1.${EXT[(a as Args).settings.format.kind]}` };
    },
    exp_preset_list: () => presets,
    exp_preset_save: (a) => {
      const { preset } = a as { preset: Preset };
      presets = [...presets.filter((p) => p.id !== preset.id), preset];
      return preset;
    },
    exp_preset_delete: (a) => {
      presets = presets.filter((p) => p.id !== (a as { id: string }).id);
      return null;
    },
  });
});
afterEach(async () => {
  cleanup();
  vi.useRealTimers();
  await setLocale("vi");
});

const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]')!;
const field = <T extends HTMLElement = HTMLInputElement>(id: string) => document.getElementById(id) as T | null;
const text = () => dialog().textContent!.replace(/\s+/g, " ");
const settle = () => vi.advanceTimersByTimeAsync(300);
const choose = (id: string, value: string) => fireEvent.change(field(id)!, { target: { value } });
const press = (key: string, init: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement ?? document.body, { key, ...init });
const startButton = () => dialog().querySelector<HTMLButtonElement>("[data-start]")!;

async function open(props: Partial<{ imageIds: string[]; onstart: (s: Settings) => Promise<unknown>; onclose: () => void }> = {}) {
  const onclose = vi.fn();
  const onstart = vi.fn<(settings: Settings) => Promise<unknown>>(async () => null);
  render(ExportDialog, { props: { imageIds: ["a", "b", "c"], onclose, onstart, ...props } });
  await settle();
  return { onclose, onstart };
}

describe("TC-E2E-EXP-003 format, name and estimate (AC-P12-21)", () => {
  const visible = () =>
    ["quality", "subsampling", "progressive", "bit_depth", "compression"].filter((f) => field(`export.file.${f}`));

  it("shows only the controls of the format, and refreshes name and estimate within 300 ms", async () => {
    await open();
    expect(text()).toContain("3 ảnh");
    expect(visible()).toEqual(["quality", "subsampling", "progressive"]);
    expect(text()).toContain("DSC1.jpg");
    expect(text()).toContain("92 MB");
    expect(estimates.at(-1)!.imageIds).toEqual(["a", "b", "c"]);

    await choose("export.file.format", "tiff");
    expect(visible()).toEqual(["bit_depth", "compression"]);
    await settle();
    expect(text()).toContain("DSC1.tif");
    expect(text()).toContain("300 MB");
    expect(estimates.at(-1)!.settings.format).toEqual({ kind: "tiff", bits: "16", compression: "lzw" });

    await choose("export.file.format", "png");
    expect(visible()).toEqual(["bit_depth"]);
    await settle();
    expect(text()).toContain("DSC1.png");

    await choose("export.file.format", "jpeg");
    await fireEvent.input(field("export.file.quality")!, { target: { value: "80" } });
    await settle();
    expect(text()).toContain("80 MB");
  });

  it("sends one request for a burst of changes and drops a late answer", async () => {
    await open();
    const before = estimates.length;
    for (const q of ["50", "60", "70"]) {
      await fireEvent.input(field("export.file.quality")!, { target: { value: q } });
      await vi.advanceTimersByTimeAsync(50);
    }
    await settle();
    expect(estimates.length).toBe(before + 1);
    expect(text()).toContain("70 MB");
  });

  it("shows size fields for the chosen mode and clamps bad numbers", async () => {
    await open();
    expect(field("export.size.allow_upscale")).toBeNull();
    await choose("export.size.resize", "longEdge");
    expect(field("export.size.allow_upscale")).not.toBeNull();
    const px = field("export.size.px")!;
    await fireEvent.input(px, { target: { value: "" } });
    await fireEvent.change(px);
    expect(px.value).toBe("2048");
    await fireEvent.input(px, { target: { value: "99999999" } });
    await fireEvent.change(px);
    expect(px.value).toBe("65000");
    await settle();
    expect(estimates.at(-1)!.settings.resize.mode).toEqual({ kind: "longEdge", px: 65000 });
    await choose("export.size.sharpen", "none");
    expect(field("export.size.sharpen_amount")).toBeNull();
  });

  it("names the wrong field, blocks the export, and recovers", async () => {
    const { onstart } = await open();
    fail = () => {
      throw {
        ...ipcError("E_INVALID_ARG", "common.error.invalid_arg"),
        params: { path: "/filenameTemplate", reason: "unknown_token" },
      };
    };
    await fireEvent.input(field("export.file.naming")!, { target: { value: "{foo}" } });
    await settle();
    const alert = dialog().querySelector('[role="alert"]')!;
    expect(alert.textContent).toBe(`Giá trị không hợp lệ cho ${viJson.export.file.naming.label}.`);
    await fireEvent.click(startButton());
    expect(onstart).not.toHaveBeenCalled();
    fail = null;
    await fireEvent.input(field("export.file.naming")!, { target: { value: "{original}" } });
    await settle();
    expect(dialog().querySelector('[role="alert"]')).toBeNull();
    await fireEvent.click(startButton());
    expect(onstart).toHaveBeenCalledTimes(1);
  });

  // TC-INT-EXP-007 (AC-P12-15): a warning, not a refusal.
  it("warns about low disk space and still lets the user start", async () => {
    lowSpace = { needBytes: 60 * 2 ** 20, freeBytes: 50 * 2 ** 20 };
    const { onstart } = await open();
    await settle();
    const warning = viJson.common.export.disk.low_space_warning;
    expect(text()).toContain(warning.replace("{need}", "60 MB").replace("{free}", "50 MB"));
    await fireEvent.click(startButton());
    expect(onstart).toHaveBeenCalled();
  });

  it("says that there is no estimate yet instead of failing", async () => {
    fail = () => {
      throw ipcError("E_INVALID_STATE", "common.error.invalid_state");
    };
    await open();
    expect(text()).toContain(viJson.common.export.dialog.estimate_none);
    expect(dialog().querySelector('[role="alert"]')).toBeNull();
  });
});

describe("export presets", () => {
  it("fills every setting from a built-in, and saves, reuses and deletes a user preset", async () => {
    const { onstart } = await open();
    await choose("export.preset.manage", "print");
    await settle();
    expect(estimates.at(-1)!.settings).toEqual({ ...presets.find((p) => p.id === "print")!.settings, presetId: "print" });
    expect(dialog().querySelector("[data-delete-preset]")).toBeNull();

    const name = field("export.preset.save")!;
    await fireEvent.input(name, { target: { value: "Giao khách Đẹp" } });
    name.focus();
    await press("Enter");
    await settle();
    expect(onstart).not.toHaveBeenCalled(); // Enter in this field saves
    expect(presets.at(-1)!.id).toBe("giao-khach-dep");
    expect(field("export.preset.manage")!.value).toBe("giao-khach-dep");

    await fireEvent.click(dialog().querySelector("[data-delete-preset]")!);
    await settle();
    expect(presets.some((p) => p.id === "giao-khach-dep")).toBe(false);
    expect(document.activeElement).toBe(field("export.preset.manage"));
  });
});

describe("TC-E2E-EXP-004 keyboard, tooltips and axe (AC-P12-22)", () => {
  it("exports with the keyboard only", async () => {
    const opener = document.body.appendChild(document.createElement("button"));
    opener.focus();
    const leaked = vi.fn();
    window.addEventListener("keydown", leaked);
    const { onstart, onclose } = await open();
    expect(document.activeElement).toBe(field("export.file.format"));

    const all = [...dialog().querySelectorAll<HTMLElement>("button, input, select")];
    all[0].focus();
    await press("Tab", { shiftKey: true });
    expect(document.activeElement).toBe(all.at(-1));
    await press("Tab");
    expect(document.activeElement).toBe(all[0]);

    field("export.file.naming")!.focus();
    await press("Enter", { isComposing: true });
    expect(onstart).not.toHaveBeenCalled(); // the IME takes this Enter
    await press("Enter");
    await tick();
    expect(onstart).toHaveBeenCalledTimes(1);
    expect(onstart.mock.calls[0][0].format).toMatchObject({ kind: "jpeg", quality: 92 });
    expect(onclose).toHaveBeenCalledTimes(1);
    await press("Escape");
    expect(onclose).toHaveBeenCalledTimes(2);
    expect(leaked).not.toHaveBeenCalled();
    window.removeEventListener("keydown", leaked);
    cleanup();
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });

  it("keeps the dialog open and shows common.error.* when the export cannot start", async () => {
    const onclose = vi.fn();
    const onstart = async () => {
      throw new LiteRawError(ipcError("E_EXPORT_DISK", "common.error.export_disk"));
    };
    await open({ onstart, onclose });
    await fireEvent.click(startButton());
    await tick();
    expect(dialog().querySelector('[role="alert"]')!.textContent).toBe(viJson.common.error.export_disk);
    expect(onclose).not.toHaveBeenCalled();
  });

  it("gives every control four tooltip fields with a short text of at most 80 characters", async () => {
    await open();
    const seen = new Set<string>();
    for (const format of ["jpeg", "tiff", "png"]) {
      await choose("export.file.format", format);
      const { interactiveWithoutKey, keys } = helpRegistry.snapshot();
      expect(interactiveWithoutKey).toEqual([]);
      keys.forEach((k) => seen.add(k));
    }
    for (const locale of ["vi", "en"]) expect(helpRegistry.missing(locale)).toEqual([]);
    expect(seen.size).toBeGreaterThan(15);
    for (const tree of [viJson, en])
      for (const leaf of Object.values(tree.export).flatMap((group) => Object.values(group))) {
        expect([...leaf.tooltip_short].length).toBeLessThanOrEqual(80);
        expect(leaf.guide_anchor).toBe("10-xu-ly-hang-loat-va-xuat-anh#xuat-anh");
        expect(JSON.stringify(leaf)).not.toMatch(/WebP|ProPhoto/);
      }
  });

  it("has no serious axe violation in either language", async () => {
    await open();
    await choose("export.size.resize", "widthHeight");
    vi.useRealTimers();
    for (const id of ["vi", "en"]) {
      await setLocale(id);
      await tick();
      const { violations } = await axe.run(dialog(), { rules: { "color-contrast": { enabled: false } } });
      expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
    }
  });
});

describe("opening from the shell", () => {
  it("Ctrl+E opens the dialog for the open images; without exp_start the export button says why", async () => {
    render(AppShell);
    await fireEvent.keyDown(window, { key: "e", code: "KeyE", ctrlKey: true });
    await settle();
    expect(text()).toContain("2 ảnh"); // one image open twice counts once
    expect(startButton().getAttribute("aria-disabled")).toBe("true");
    expect(startButton().title).toBe(viJson.common.shell.coming_soon);
    await press("Escape");
    expect(dialog()).toBeNull();
  });
});
